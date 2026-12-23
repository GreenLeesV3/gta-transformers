//! What he picks up: people, vehicles and loose things of GTA's. The library decides when he takes, throws or drops it and where his hands
//! are; here GTA's thing goes along with them, flies, and does harm where it lands.
//! A vehicle or a thing is placed in his hands every frame. A person hangs from them as a ragdoll, drawn there by speed.
use crate::crowd::{Crowd, Near};
use crate::natives::{Natives, World, b, f, hash as h, i};
use glam::{Mat3, Quat, Vec3, Vec3Swizzles};
use std::collections::HashSet;
use tf_host::engine::Frame;
use tf_host::fight::{Hold, Offer};
use tf_host::parts::Pose;

/// From his middle to the nearest side of what he can take. He stops 1.85 m from a car's side **[measured]**.
const REACH: f32 = 3.2;
/// Half of the longest and the widest he can lift: a van, not a bus.
const LONG: f32 = 3.6;
const WIDE: f32 = 1.8;
/// Half a lamp post.
const POST: f32 = 5.;
/// Seconds until it lies in his hands as it should.
const SNATCH: f32 = 0.35;
/// How fast he throws a person, a loose thing and a vehicle (m/s). The original's are 30 to 75, too fast for GTA's streets **[guessed]**.
const THROWS: [f32; 3] = [30., 36., 27.];
const GRAVITY: f32 = 9.8;
/// So much speed lost at once is an impact (m/s).
const IMPACT: f32 = 7.;

struct Carried {
    id: i32,
    person: bool,
    car: bool,
    hold: Hold,
    model: u64,
    /// Half its size, and its middle seen from where GTA counts its place.
    size: Vec3,
    middle: Vec3,
    /// GTA could have taken it away: held by us, and given back later.
    ours: bool,
    /// How it lay in his hands at first, and for how long he has had it.
    first: Option<Pose>,
    since: f32,
    /// Where it was before.
    home: Pose,
}
struct Flying {
    thing: Carried,
    age: f32,
    thrown: bool,
    from: Vec3,
    speed: Vec3,
    rests: f32,
    /// Whom it has hit already.
    met: Vec<i32>,
    landed: bool,
}
#[derive(Default)]
pub struct Grab {
    /// His own parts are objects of GTA's too.
    mine: HashSet<i32>,
    /// Loose things and dead people close to him.
    loose: Vec<(Near, Hold)>,
    /// Models that turned out not to move.
    fixed: HashSet<u64>,
    looked: u32,
    carried: Option<Carried>,
    flying: Vec<Flying>,
    offered: Option<i32>,
    /// What he held is no longer there: the library has to hear of it.
    lost: bool,
    /// He has done something the police should hear of.
    pub crime: bool,
    pub notes: Vec<String>,
}
fn extent(n: &Natives, model: u64) -> Option<(Vec3, Vec3)> {
    let [low, high] = n.size(model);
    let (size, middle) = ((high - low) / 2., (high + low) / 2.);
    (size.is_finite() && middle.is_finite() && size.min_element() >= 0.).then_some((size, middle))
}
/// How he would take a loose thing of this size. None: too small to see, or too big.
fn hold_for(size: Vec3) -> Option<Hold> {
    let mut s = size.to_array();
    s.sort_by(f32::total_cmp);
    match s {
        [_, wide, long] if long > 1.2 && wide < 0.45 && long <= POST => Some(Hold::Pole),
        [_, _, long] if long < 0.15 => None,
        [_, _, long] if long < 0.6 => Some(Hold::Small),
        [_, wide, long] if long <= 2.6 && wide <= WIDE => Some(Hold::Block),
        _ => None,
    }
}
/// Where it belongs in his hands, seen from them: the hands' own upward side points down once he has lifted it.
fn seat(hold: Hold, size: Vec3, first: Quat) -> Pose {
    match hold {
        // He holds it by its top and turns it over his head: it lies on his palms.
        Hold::Block => {
            let ahead = (first * Vec3::Y).with_z(0.).normalize_or(Vec3::Y);
            Pose { position: Vec3::NEG_Z * size.z, rotation: Quat::from_rotation_z((-ahead.x).atan2(ahead.y)) }
        }
        // By its end, its length along the hand.
        Hold::Pole => {
            let (long, along) = [(size.x, Vec3::X), (size.y, Vec3::Y), (size.z, Vec3::Z)].into_iter().max_by(|a, b| a.0.total_cmp(&b.0)).unwrap_or((size.z, Vec3::Z));
            Pose { position: Vec3::Z * long * 0.85, rotation: Quat::from_rotation_arc(along, Vec3::Z) }
        }
        Hold::Small => Pose { position: Vec3::ZERO, rotation: Quat::IDENTITY },
    }
}
/// The speed with which something thrown from `from` comes down at `to`; as far as it goes when that is too far.
fn launch(from: Vec3, to: Vec3, speed: f32) -> Vec3 {
    let flat = (to - from).with_z(0.);
    let (d, up) = (flat.length(), to.z - from.z);
    let ahead = flat.normalize_or(Vec3::Y);
    let v = speed * speed;
    let root = v * v - GRAVITY * (GRAVITY * d * d + 2. * up * v);
    let rise = if d < 0.5 { return (to - from).normalize_or(Vec3::NEG_Z) * speed } else if root > 0. { (v - root.sqrt()) / (GRAVITY * d) } else { 0.6 };
    (ahead + Vec3::Z * rise).normalize() * speed
}
impl Grab {
    pub fn new(mine: impl Iterator<Item = i32>) -> Self { Self { mine: mine.collect(), ..Default::default() } }
    pub fn carries(&self) -> bool { self.carried.is_some() }
    pub fn swings(&self) -> bool { self.carried.as_ref().is_some_and(|c| c.hold == Hold::Pole) }
    pub fn lost(&self) -> bool { self.lost }
    /// Not to be pushed or counted as hit by his body: what he holds, and what has just left his hands.
    pub fn apart(&self) -> Vec<i32> { self.carried.iter().map(|c| c.id).chain(self.flying.iter().filter(|f| f.age < 1.5).map(|f| f.thing.id)).collect() }
    /// Loose things and the dead, a few times a second. `at`: his place.
    fn look(&mut self, n: &Natives, me: i32, at: Vec3) {
        self.loose.clear();
        let close = |id: i32, far: f32| { let p = n.vector(h::GET_ENTITY_COORDS, &[i(id), 1]); (p.is_finite() && p.distance(at) < far).then_some(p) };
        for id in n.all(World::Things) {
            if self.mine.contains(&id) || !n.exists(id) { continue }
            let Some(p) = close(id, REACH + LONG + 1.) else { continue };
            let model = n.call(h::GET_ENTITY_MODEL, &[i(id)]) as u32 as u64;
            // What people wear or hold is fixed to them.
            if self.fixed.contains(&model) || n.is(h::IS_ENTITY_ATTACHED, &[i(id)]) || !n.is(h::IS_ENTITY_VISIBLE, &[i(id)]) || !n.is(h::DOES_ENTITY_HAVE_PHYSICS, &[i(id)]) { continue }
            let Some((size, middle)) = extent(n, model) else { continue };
            let Some(hold) = hold_for(size) else { continue };
            let turned = n.rotation(id);
            self.loose.push((Near { id, person: false, size, at: p + turned * middle, ahead: turned * Vec3::Y, away: p.distance(at) }, hold));
        }
        for id in n.all(World::People) {
            if id == me || !n.exists(id) || !n.is(h::IS_ENTITY_DEAD, &[i(id), 0]) || n.is(h::IS_PED_IN_ANY_VEHICLE, &[i(id), 0]) { continue }
            let Some(p) = close(id, REACH + 2.) else { continue };
            self.loose.push((Near { id, person: true, size: Vec3::new(0.35, 0.35, 0.3), at: p, ahead: Vec3::Y, away: p.distance(at) }, Hold::Small));
        }
    }
    /// What he takes when the button is pressed now: the nearest in front of him.
    pub fn offer(&mut self, n: &Natives, me: i32, crowd: &Crowd, him: &Frame, ahead: Vec3) -> Option<Offer> {
        if self.carried.is_some() || him.load.is_some() { return None }
        self.lost = false;
        if self.looked % 12 == 0 { self.look(n, me, him.position) }
        self.looked = self.looked.wrapping_add(1);
        let people = crowd.near.iter().filter_map(|o| {
            let hold = if o.person { Hold::Small } else if o.size.y <= LONG && o.size.x <= WIDE && o.size.z <= WIDE { Hold::Block } else { return None };
            Some((o, hold))
        });
        let best = people.chain(self.loose.iter().map(|(o, h)| (o, *h))).filter(|(o, _)| !self.flying.iter().any(|f| f.thing.id == o.id)).filter_map(|(o, hold)| {
            let (to, gap) = o.edge(him.position);
            let off = to.dot(ahead);
            // Its foot or its top is within his arms' reach; a post reaches far above.
            let there = gap < REACH && (off > 0.3 || gap < 0.3) && o.at.z - o.size.z < him.position.z + 3.5 && o.at.z + o.size.z > him.position.z - 1.2;
            there.then_some((gap.max(0.) + (1. - off) * 2. + if o.person { 0. } else { 0.4 }, o, hold))
        }).min_by(|a, b| a.0.total_cmp(&b.0));
        let (_, o, hold) = best.filter(|(_, o, _)| n.exists(o.id))?;
        self.offered = Some(o.id);
        Some(Offer { id: o.id, hold, at: o.at, half: o.size.max_element() })
    }
    fn take(&mut self, n: &Natives, crowd: &mut Crowd, id: i32) {
        let e = i(id);
        let person = n.is(h::IS_ENTITY_A_PED, &[e]);
        let car = !person && n.is(h::IS_ENTITY_A_VEHICLE, &[e]);
        let model = n.call(h::GET_ENTITY_MODEL, &[e]) as u32 as u64;
        let (size, middle) = if person { (Vec3::new(0.35, 0.35, 0.9), Vec3::ZERO) } else { extent(n, model).unwrap_or((Vec3::splat(0.5), Vec3::ZERO)) };
        let hold = if person { Hold::Small } else if car { Hold::Block } else { hold_for(size).unwrap_or(Hold::Block) };
        // While he has it, GTA may not clear it away.
        let mut ours = crowd.hand_over(id);
        if !ours && !n.is(h::IS_ENTITY_A_MISSION_ENTITY, &[e]) {
            n.call(h::SET_ENTITY_AS_MISSION_ENTITY, &[e, 1, 0]);
            ours = true;
        }
        let home = Pose { position: n.vector(h::GET_ENTITY_COORDS, &[e, 1]), rotation: n.rotation(id) };
        if person {
            n.call(h::SET_PED_CAN_RAGDOLL, &[e, 1]);
            n.call(h::SET_PED_TO_RAGDOLL, &[e, 8000, 8000, 0, 0, 0, 0]);
            if !n.is(h::IS_ENTITY_DEAD, &[e, 0]) { n.call(h::PLAY_PAIN, &[e, 7, 0, 0]); }
        } else {
            n.call(h::SET_ENTITY_COLLISION, &[e, 0, 1]);
            n.call(h::FREEZE_ENTITY_POSITION, &[e, 1]);
        }
        self.crime |= person || car;
        self.notes.push(format!("he picks up {} {id} ({:.1} x {:.1} x {:.1} m, {hold:?})", if person { "person" } else if car { "vehicle" } else { "thing" }, size.x * 2., size.y * 2., size.z * 2.));
        self.loose.clear();
        self.carried = Some(Carried { id, person, car, hold, model, size, middle, ours, first: None, since: 0., home });
    }
    /// Every frame, after he has been placed: what he holds goes with his hands, what flies is watched.
    pub fn carry(&mut self, n: &Natives, ped: i32, crowd: &mut Crowd, him: &Frame, shift: Vec3, dt: f32) {
        self.fly(n, ped, crowd, dt);
        let Some(load) = him.load else {
            // He has nothing, and nobody said how it left his hands.
            if self.carried.is_some() { self.release(n, him, None) }
            return;
        };
        if self.carried.as_ref().is_some_and(|c| c.id != load.id) { self.release(n, him, None) }
        if !n.exists(load.id) {
            if !self.lost { self.notes.push(format!("what he held is gone: {}", load.id)) }
            (self.lost, self.carried) = (true, None);
            return;
        }
        let Some(grip) = load.grip else { return };
        if self.carried.is_none() { self.take(n, crowd, load.id) }
        let Some(c) = &mut self.carried else { return };
        let e = i(c.id);
        let hand = Pose { position: grip.position + shift, rotation: grip.rotation };
        let now = n.vector(h::GET_ENTITY_COORDS, &[e, 1]);
        if !hand.position.is_finite() || !hand.rotation.is_finite() || !now.is_finite() { return }
        c.since += dt;
        if c.person {
            if !n.is(h::IS_PED_RAGDOLL, &[e]) { n.call(h::SET_PED_TO_RAGDOLL, &[e, 8000, 8000, 0, 0, 0, 0]); } else { n.call(h::RESET_PED_RAGDOLL_TIMER, &[e]); }
            n.call(h::SET_ENTITY_NO_COLLISION_ENTITY, &[e, i(ped), 1]);
            let to = hand.position - now;
            // Caught on something: he pulls them out of it.
            if c.since > 1. && to.length() > 4. { n.place(c.id, hand.position) }
            let v = (to * 0.5 / dt.max(0.008)).clamp_length_max(16.) + him.velocity;
            n.call(h::SET_ENTITY_VELOCITY, &[e, f(v.x), f(v.y), f(v.z)]);
            return;
        }
        let back = hand.rotation.inverse();
        let first = *c.first.get_or_insert_with(|| {
            let turned = n.rotation(c.id);
            Pose { position: back * (now + turned * c.middle - hand.position), rotation: back * turned }
        });
        let there = seat(c.hold, c.size, first.rotation);
        let k = (c.since / SNATCH).clamp(0., 1.);
        let k = k * k * (3. - 2. * k);
        let turned = (hand.rotation * first.rotation.slerp(there.rotation, k)).normalize();
        let middle = hand.position + hand.rotation * first.position.lerp(there.position, k);
        n.place(c.id, middle - turned * c.middle);
        n.turn(c.id, turned);
    }
    /// It leaves his hands: thrown at a place, or let fall.
    pub fn release(&mut self, n: &Natives, him: &Frame, throw: Option<(Vec3, Vec3)>) {
        let Some(c) = self.carried.take() else { return };
        if !n.exists(c.id) { return }
        let e = i(c.id);
        self.free(n, &c);
        let from = n.vector(h::GET_ENTITY_COORDS, &[e, 1]);
        let v = match throw {
            Some((to, moves)) => {
                let speed = THROWS[if c.person { 0 } else if c.car { 2 } else { 1 }];
                // Where it will be when the throw arrives.
                launch(from, to + moves * (to.distance(from) / speed).min(2.5), speed)
            }
            None => him.velocity.clamp_length_max(8.),
        };
        if v.is_finite() { n.call(h::SET_ENTITY_VELOCITY, &[e, f(v.x), f(v.y), f(v.z)]); }
        if throw.is_some() && !c.person {
            let spin = Vec3::Z.cross(v.normalize_or(Vec3::Y)) * if c.car { 2.5 } else { 6. };
            n.call(h::SET_ENTITY_ANGULAR_VELOCITY, &[e, f(spin.x), f(spin.y), f(spin.z)]);
        }
        if throw.is_some() { self.crime = true }
        self.notes.push(match throw { Some((to, _)) => format!("he throws {} at {:.0} m/s, {:.0} m away", c.id, v.length(), to.distance(from)), None => format!("he lets go of {}", c.id) });
        self.flying.push(Flying { thing: c, age: 0., thrown: throw.is_some(), from, speed: v, rests: 0., met: vec![], landed: false });
    }
    /// GTA moves it again.
    fn free(&self, n: &Natives, c: &Carried) {
        let e = i(c.id);
        if c.person { n.call(h::SET_PED_TO_RAGDOLL, &[e, 3000, 5000, 0, 0, 0, 0]); return }
        n.call(h::SET_ENTITY_COLLISION, &[e, 1, 1]);
        n.call(h::FREEZE_ENTITY_POSITION, &[e, 0]);
        if !c.car { n.call(h::SET_ENTITY_DYNAMIC, &[e, 1]); }
        n.call(h::ACTIVATE_PHYSICS, &[e]);
    }
    /// What has left his hands: whom it hits, and what becomes of itself.
    fn fly(&mut self, n: &Natives, ped: i32, crowd: &Crowd, dt: f32) {
        let mut flying = std::mem::take(&mut self.flying);
        flying.retain_mut(|t| {
            let c = &t.thing;
            if !n.exists(c.id) { return false }
            let e = i(c.id);
            t.age += dt;
            let v = n.vector(h::GET_ENTITY_VELOCITY, &[e]);
            let at = n.vector(h::GET_ENTITY_COORDS, &[e, 1]);
            if !v.is_finite() || !at.is_finite() { return false }
            // Some things of the map cannot move, whatever is done to them: back to where it stood, and never again.
            if !c.person && !c.car && t.age > 0.4 && t.age < 2. && at.distance(t.from) < 0.05 && v.length() < 0.5 && at.distance(c.home.position) > 0.5 {
                self.notes.push(format!("{} does not move by itself (model {:#x}): put back", c.id, c.model));
                self.fixed.insert(c.model);
                n.place(c.id, c.home.position);
                n.turn(c.id, c.home.rotation);
                if c.ours { n.let_go(c.id) }
                return false;
            }
            let fast = t.speed.length().max(v.length());
            if t.thrown && fast > 6. {
                // Everyone in its way.
                for o in &crowd.near {
                    let near = c.size.max_element().min(2.4) + if o.person { 0.7 } else { o.size.x + 0.3 };
                    if o.id == c.id || t.met.contains(&o.id) || o.at.distance(at) > near + if o.person { 0. } else { o.size.y } || !n.exists(o.id) { continue }
                    if !o.person && o.edge(at).1 > c.size.max_element().min(2.4) + 0.3 { continue }
                    t.met.push(o.id);
                    let id = i(o.id);
                    self.notes.push(format!("{} hits {} {} at {fast:.0} m/s", c.id, if o.person { "person" } else { "vehicle" }, o.id));
                    if o.person {
                        let push = t.speed * 0.6 + Vec3::Z * 2.;
                        n.call(h::SET_PED_TO_RAGDOLL, &[id, 3000, 5000, 0, 0, 0, 0]);
                        n.call(h::SET_ENTITY_VELOCITY, &[id, f(push.x), f(push.y), f(push.z)]);
                        wound(n, o.id, ped, fast * if c.person { 4. } else { 8. });
                    } else {
                        dent(n, o.id, at, fast * if c.car { 30. } else { 12. });
                    }
                }
            }
            let shock = (t.speed - v).length();
            if t.thrown && t.age > 0.05 && shock > IMPACT {
                if c.person { wound(n, c.id, ped, shock * 9.) }
                if c.car {
                    dent(n, c.id, at + t.speed.normalize_or(Vec3::NEG_Z), shock * 40.);
                    // Hard enough, and it burns; GTA lets it blow up in the end.
                    let engine = n.float(h::GET_VEHICLE_ENGINE_HEALTH, &[e]) - shock * 45.;
                    if engine.is_finite() { n.call(h::SET_VEHICLE_ENGINE_HEALTH, &[e, f(engine.max(-250.))]); }
                }
                if !t.landed { self.notes.push(format!("{} strikes something at {:.0} m/s after {:.1} s, {:.0} m on", c.id, t.speed.length(), t.age, at.xy().distance(t.from.xy()))) }
                t.landed = true;
            }
            t.speed = v;
            t.rests = if v.length() < 1. { t.rests + dt } else { 0. };
            let over = t.age > 8. || (t.age > 2. && t.rests > 0.5);
            if over && c.ours { n.let_go(c.id) }
            !over
        });
        self.flying = flying;
    }
    /// Nothing of GTA's stays in his hands or in ours. Safe to call twice.
    pub fn end(&mut self, n: &Natives) {
        if let Some(c) = self.carried.take() && n.exists(c.id) {
            self.free(n, &c);
            if c.ours { n.let_go(c.id) }
        }
        for t in self.flying.drain(..) { if t.thing.ours && n.exists(t.thing.id) { n.let_go(t.thing.id) } }
        self.loose.clear();
    }
}
fn wound(n: &Natives, id: i32, by: i32, harm: f32) {
    if n.is(h::IS_ENTITY_DEAD, &[i(id), 0]) { return }
    n.call(h::SET_ENTITY_HEALTH, &[i(id), i((n.call(h::GET_ENTITY_HEALTH, &[i(id)]) - harm as i32).max(0)), i(by), 0]);
}
/// A dent where something at `from` struck it.
fn dent(n: &Natives, id: i32, from: Vec3, harm: f32) {
    let side = (Mat3::from_quat(n.rotation(id)).transpose() * (from - n.vector(h::GET_ENTITY_COORDS, &[i(id), 1]))).clamp(Vec3::splat(-2.5), Vec3::splat(2.5));
    n.call(h::SET_VEHICLE_DAMAGE, &[i(id), f(side.x), f(side.y), f(side.z), f(harm), f(300.), b(true)]);
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_throw_comes_down_where_it_was_aimed() {
        for (from, to) in [(Vec3::new(0., 0., 6.), Vec3::new(20., 5., 0.)), (Vec3::Z * 6., Vec3::new(-3., 45., 9.)), (Vec3::ZERO, Vec3::new(2., 0., 0.))] {
            let v = launch(from, to, 27.);
            assert!((v.length() - 27.).abs() < 0.01);
            let t = (to - from).xy().length() / v.xy().length();
            let end = from + v * t - Vec3::Z * GRAVITY * t * t / 2.;
            assert!(end.distance(to) < 0.05, "{end} is not {to}");
        }
        // Too far: as far as it goes.
        let v = launch(Vec3::ZERO, Vec3::X * 900., 27.);
        assert!(v.z > 10. && v.x > 20.);
    }
    #[test]
    fn he_takes_things_as_their_size_says() {
        let of = |x, y, z| hold_for(Vec3::new(x, y, z));
        assert_eq!([of(0.1, 0.1, 0.1), of(0.3, 0.3, 0.5), of(0.5, 0.6, 0.9), of(0.2, 0.15, 3.), of(0.2, 0.2, 8.), of(3., 6., 3.)], [None, Some(Hold::Small), Some(Hold::Block), Some(Hold::Pole), None, None]);
    }
    #[test]
    fn a_car_lies_on_his_palms_and_a_post_stands_in_his_hand() {
        let size = Vec3::new(1., 2.4, 0.7);
        // Lifted, his hands' upward side points down, as the library turns them.
        let hand = Quat::from_rotation_x(std::f32::consts::PI);
        let s = seat(Hold::Block, size, Quat::from_rotation_z(1.));
        assert!((hand * s.position).distance(Vec3::Z * 0.7) < 1e-3);
        assert!((s.rotation * Vec3::Y).angle_between(Quat::from_rotation_z(1.) * Vec3::Y) < 1e-3);
        let s = seat(Hold::Pole, Vec3::new(0.2, 3., 0.2), Quat::IDENTITY);
        assert!((s.rotation * Vec3::Y).distance(Vec3::Z) < 1e-3 && (s.position.z - 2.55).abs() < 1e-3);
    }
}
