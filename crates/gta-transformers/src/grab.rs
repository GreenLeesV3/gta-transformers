//! What he picks up: people, vehicles and loose things of GTA's. The library decides when he takes, throws or drops it and where his hands
//! are; here GTA's thing goes along with them, flies, and does harm where it lands.
//! A vehicle or a thing is placed in his hands every frame. A person hangs from them by the hips, limp.
//! Most things of the street are fixed to it until something breaks them loose: that happens while he lifts them (`Rip`).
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

/// How far a thing has been torn from its place.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Rip {
    /// Harder and harder, so many frames already.
    Tearing(u32),
    /// A copy that was never fixed took its place, and is tried the same way.
    Copy(u32),
    /// GTA moves it.
    Loose,
    /// GTA will not move it: it flies by our own reckoning.
    Never,
}
/// The jolts that tear it loose (m/s), one a frame. No more than it takes, or its parts come off too.
const JOLTS: [f32; 8] = [3., 3., 6., 6., 12., 12., 20., 20.];

/// The pull on a limp person's hips. How much a jolt does there is not known, and changes with the body: it is measured all the time.
struct Leash { last: Option<Vec3>, speed: Vec3, jolt: Vec3, bite: f32, off: f32, failed: u32, worst: f32 }
impl Default for Leash {
    fn default() -> Self { Self { last: None, speed: Vec3::ZERO, jolt: Vec3::ZERO, bite: 0.6, off: 0., failed: 0, worst: 0. } }
}
impl Leash {
    /// The next jolt, for hips now at `at` that should be at `to`, which itself moves at `with`.
    fn pull(&mut self, at: Vec3, to: Vec3, with: Vec3, dt: f32) -> Vec3 {
        let speed = self.last.map_or(with, |l| (at - l) / dt);
        let fall = Vec3::Z * GRAVITY * dt;
        if self.last.is_some() && self.jolt.length() > 0.3 {
            // What the last jolt did, along itself.
            let did = (speed - self.speed + fall).dot(self.jolt) / self.jolt.length_squared();
            self.bite = (self.bite + (did.clamp(0., 40.) - self.bite) * 0.3).clamp(0.05, 20.);
        }
        (self.last, self.speed) = (Some(at), speed);
        // It is seen after GTA has moved it once more.
        let want = with + ((to - at - with * dt) * 9.).clamp_length_max(14.);
        self.jolt = ((want - speed) * 0.6 / self.bite + fall / self.bite).clamp_length_max(60.);
        self.jolt
    }
}
struct Carried {
    /// The library's number for it. A copy or a broken off part has another one of GTA's.
    key: i32,
    id: i32,
    rip: Rip,
    /// Where it was last put.
    put: Vec3,
    leash: Leash,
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
    /// Every object there was before it broke.
    near: HashSet<i32>,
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
    drive: Option<Drive>,
}
/// The flight of a thing by our own reckoning, until GTA is seen to move it.
struct Drive { at: Vec3, turned: Quat, speed: Vec3, spin: Vec3, dt: f32, moved: u32 }
#[derive(Default)]
pub struct Grab {
    /// His own parts are objects of GTA's too.
    mine: HashSet<i32>,
    /// Loose things and dead people close to him.
    loose: Vec<(Near, Hold)>,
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
            if n.is(h::IS_ENTITY_ATTACHED, &[i(id)]) || !n.is(h::IS_ENTITY_VISIBLE, &[i(id)]) || !n.is(h::DOES_ENTITY_HAVE_PHYSICS, &[i(id)]) { continue }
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
            // A thing has to be able to move, or it cannot be torn loose.
            n.call(h::SET_ENTITY_COLLISION, &[e, b(!car), 1]);
            n.call(h::FREEZE_ENTITY_POSITION, &[e, b(car)]);
        }
        self.crime |= person || car;
        self.notes.push(format!("he picks up {} {id} ({:.1} x {:.1} x {:.1} m, {hold:?})", if person { "person" } else if car { "vehicle" } else { "thing" }, size.x * 2., size.y * 2., size.z * 2.));
        self.loose.clear();
        self.carried = Some(Carried { key: id, id, rip: if person || car { Rip::Loose } else { Rip::Tearing(0) }, put: home.position, leash: Leash::default(), person, car, hold, model, size, middle, ours, first: None, near: HashSet::new(), since: 0., home });
    }
    /// Every frame, after he has been placed: what he holds goes with his hands, what flies is watched.
    pub fn carry(&mut self, n: &Natives, ped: i32, crowd: &mut Crowd, him: &Frame, shift: Vec3, dt: f32) {
        self.fly(n, ped, crowd, dt);
        let Some(load) = him.load else {
            // He has nothing, and nobody said how it left his hands.
            if self.carried.is_some() { self.release(n, him, None) }
            return;
        };
        if self.carried.as_ref().is_some_and(|c| c.key != load.id) { self.release(n, him, None) }
        if !n.exists(self.carried.as_ref().map_or(load.id, |c| c.id)) {
            if !self.lost { self.notes.push(format!("what he held is gone: {}", load.id)) }
            (self.lost, self.carried) = (true, None);
            return;
        }
        let Some(grip) = load.grip else { return };
        if self.carried.is_none() { self.take(n, crowd, load.id) }
        let Some(c) = &mut self.carried else { return };
        if !c.person && !c.car { rip(n, c, ped, &mut self.notes) }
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
            // Into his hand all at once; then he has them by the hips, and the rest of them swings.
            let l = &mut c.leash;
            l.off = if c.since > 1. && to.length() > 1.6 { l.off + dt } else { 0. };
            if l.off > 0.5 { (l.off, l.failed, c.since) = (0., l.failed + 1, 0.) }
            if c.since < SNATCH || l.failed > 2 {
                let v = (to * 0.5 / dt.max(0.008)).clamp_length_max(16.) + him.velocity;
                n.call(h::SET_ENTITY_VELOCITY, &[e, f(v.x), f(v.y), f(v.z)]);
                (l.last, l.jolt, c.put) = (None, Vec3::ZERO, hand.position);
                return;
            }
            // How his hand moves: he tosses them up and catches them.
            let with = ((hand.position - c.put) / dt.max(0.004)).clamp_length_max(45.);
            c.put = hand.position;
            if c.since > 1. { l.worst = l.worst.max(to.length()) }
            let v = l.pull(now, hand.position, with, dt.max(0.004));
            if v.is_finite() { n.jolt(c.id, v, false) } else { c.leash = Leash { failed: 3, ..Default::default() } }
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
        c.put = middle - turned * c.middle;
        n.place(c.id, c.put);
        n.turn(c.id, turned);
        if c.car { return }
        // Upward, so that the next frame shows whether GTA moves it; once it does it is held still.
        match c.rip {
            Rip::Tearing(k) | Rip::Copy(k) => n.jolt(c.id, Vec3::Z * JOLTS[(k as usize).min(JOLTS.len() - 1)], true),
            _ => { n.call(h::SET_ENTITY_VELOCITY, &[e, 0, 0, 0]); }
        }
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
        let v = if v.is_finite() { v } else { Vec3::ZERO };
        n.call(h::SET_ENTITY_VELOCITY, &[e, f(v.x), f(v.y), f(v.z)]);
        let spin = if throw.is_some() && !c.person { Vec3::Z.cross(v.normalize_or(Vec3::Y)) * if c.car { 2.5 } else { 6. } } else { Vec3::ZERO };
        if spin != Vec3::ZERO { n.call(h::SET_ENTITY_ANGULAR_VELOCITY, &[e, f(spin.x), f(spin.y), f(spin.z)]); }
        if c.person { self.notes.push(format!("{} hung from his hand: at most {:.1} m off, a jolt counts {:.2}, {} times lost", c.id, c.leash.worst, c.leash.bite, c.leash.failed)) }
        if throw.is_some() { self.crime = true }
        self.notes.push(match throw { Some((to, _)) => format!("he throws {} at {:.0} m/s, {:.0} m away", c.id, v.length(), to.distance(from)), None => format!("he lets go of {}", c.id) });
        // Whatever GTA makes of it: a thing leaves his hands at once, and comes down.
        let drive = (!c.person && !c.car).then(|| Drive { at: from, turned: n.rotation(c.id), speed: v, spin, dt: 0., moved: 0 });
        self.flying.push(Flying { thing: c, age: 0., thrown: throw.is_some(), from, speed: v, rests: 0., met: vec![], landed: false, drive });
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
            let mut v = n.vector(h::GET_ENTITY_VELOCITY, &[e]);
            let mut at = n.vector(h::GET_ENTITY_COORDS, &[e, 1]);
            if !v.is_finite() || !at.is_finite() { return false }
            if let Some(d) = &mut t.drive {
                if d.step(n, c, at, ped, dt) {
                    self.notes.push(format!("GTA moves {} by itself {:.2} s after it left his hands", c.id, t.age));
                    v = d.speed;
                    t.drive = None;
                } else { (at, v) = (d.at, d.speed) }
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
            if over && t.drive.is_some() { self.notes.push(format!("{} (model {:#x}) came down by our own reckoning: GTA never moved it", c.id, c.model)) }
            if over && c.ours { n.let_go(c.id) }
            !over
        });
        self.flying = flying;
    }
    /// Nothing of GTA's stays in his hands or in ours. Safe to call twice.
    pub fn end(&mut self, n: &Natives) {
        if let Some(c) = self.carried.take() && n.exists(c.id) {
            self.free(n, &c);
            if !c.person && !c.car && c.rip != Rip::Loose { settle(n, &c) }
            if c.ours { n.let_go(c.id) }
        }
        for t in self.flying.drain(..).filter(|t| n.exists(t.thing.id)) {
            if t.drive.is_some() { settle(n, &t.thing) }
            if t.thing.ours { n.let_go(t.thing.id) }
        }
        self.loose.clear();
    }
}
/// Out of the ground, while he lifts it. `put`: where it was placed in the last frame; what GTA moves is a little further by now.
fn rip(n: &Natives, c: &mut Carried, ped: i32, notes: &mut Vec<String>) {
    let (k, copy) = match c.rip { Rip::Tearing(k) => (k, false), Rip::Copy(k) => (k, true), _ => return };
    n.call(h::SET_ENTITY_NO_COLLISION_ENTITY, &[i(c.id), i(ped), 1]);
    let kind = if copy { "a copy of it" } else { "it" };
    if k == 0 {
        n.call(h::SET_ENTITY_DYNAMIC, &[i(c.id), 1]);
        n.call(h::ACTIVATE_PHYSICS, &[i(c.id)]);
        c.near = n.all(World::Things).into_iter().collect();
    } else if n.vector(h::GET_ENTITY_COORDS, &[i(c.id), 1]).z - c.put.z > 0.015 {
        notes.push(format!("{} broke loose: {kind} moved after {k} jolts (model {:#x})", c.id, c.model));
        c.loose(n);
        return;
    } else if let Some(part) = n.all(World::Things).into_iter().find(|o| !c.near.contains(o) && n.exists(*o) && n.call(h::GET_ENTITY_MODEL, &[i(*o)]) as u32 as u64 == c.model && n.vector(h::GET_ENTITY_COORDS, &[i(*o), 1]).distance(c.put) < 4.) {
        // It broke off: that is what he holds, and the stump stays where it stood.
        notes.push(format!("{} broke off as {part} after {k} jolts (model {:#x})", c.id, c.model));
        n.place(c.id, c.home.position);
        n.turn(c.id, c.home.rotation);
        n.call(h::FREEZE_ENTITY_POSITION, &[i(c.id), 1]);
        if c.ours { n.let_go(c.id) }
        n.call(h::SET_ENTITY_AS_MISSION_ENTITY, &[i(part), 1, 0]);
        (c.id, c.ours) = (part, true);
        c.loose(n);
        return;
    }
    if (k as usize) < JOLTS.len() {
        c.rip = if copy { Rip::Copy(k + 1) } else { Rip::Tearing(k + 1) };
        return;
    }
    // One that belongs to a mission is never exchanged.
    let other = if copy || !c.ours { 0 } else { n.copy(c.model, c.put) };
    if other != 0 {
        n.turn(other, n.rotation(c.id));
        n.delete_object(c.id);
        n.call(h::SET_ENTITY_AS_MISSION_ENTITY, &[i(other), 1, 0]);
        n.call(h::FREEZE_ENTITY_POSITION, &[i(other), 0]);
        (c.id, c.rip) = (other, Rip::Copy(0));
        return;
    }
    notes.push(format!("{} (model {:#x}) does not move, whatever is done to it", c.id, c.model));
    c.loose(n);
    c.rip = Rip::Never;
}
impl Carried {
    /// In his hands it passes through everything.
    fn loose(&mut self, n: &Natives) {
        self.rip = Rip::Loose;
        n.call(h::SET_ENTITY_COLLISION, &[i(self.id), 0, 1]);
    }
}
/// Half its thickness when it lies on its broad side.
fn flat(size: Vec3) -> (f32, Vec3) {
    [(size.x, Vec3::X), (size.y, Vec3::Y), (size.z, Vec3::Z)].into_iter().min_by(|a, b| a.0.total_cmp(&b.0)).unwrap_or((size.z, Vec3::Z))
}
/// Nothing may hang in the air: down to the ground with it, at once.
fn settle(n: &Natives, c: &Carried) {
    let p = n.vector(h::GET_ENTITY_COORDS, &[i(c.id), 1]);
    if let Some(z) = n.ground(p) { n.place(c.id, p.with_z(z + c.size.z - c.middle.z)); n.turn(c.id, Quat::IDENTITY) }
}
impl Drive {
    /// One frame on. True: GTA has it now.
    fn step(&mut self, n: &Natives, c: &Carried, found: Vec3, ped: i32, dt: f32) -> bool {
        let e = i(c.id);
        // Placed in the last frame, and given its speed: has it gone on by itself since?
        let way = self.speed * self.dt;
        self.moved = if way.length() > 0.03 && (found - self.at).dot(way) > way.length_squared() * 0.4 { self.moved + 1 } else { 0 };
        if self.moved >= 2 {
            n.call(h::SET_ENTITY_VELOCITY, &[e, f(self.speed.x), f(self.speed.y), f(self.speed.z)]);
            return true;
        }
        self.dt = dt;
        if self.speed == Vec3::ZERO && self.spin == Vec3::ZERO && self.moved == 0 && self.rests(n, c, ped) { return false }
        self.speed.z -= GRAVITY * dt;
        self.turned = (Quat::from_scaled_axis(self.spin * dt) * self.turned).normalize();
        let (thick, side) = flat(c.size);
        let middle = self.at + self.turned * c.middle;
        let mut next = middle + self.speed * dt;
        let ahead = self.speed.normalize_or(Vec3::NEG_Z);
        if let Some((p, normal, id)) = n.met(middle, next + ahead * thick.max(0.1), c.id) && id != ped {
            let normal = if normal.is_finite() && normal.length() > 0.5 { normal.normalize() } else { -ahead };
            next = p + normal * thick.max(0.05);
            let into = self.speed.dot(normal).min(0.);
            self.speed = (self.speed - normal * into) * 0.6 - normal * into * 0.3;
            self.spin *= 0.5;
            // It comes to rest on its broad side.
            if normal.z > 0.5 && self.speed.length() < 2.5 {
                (self.speed, self.spin) = (Vec3::ZERO, Vec3::ZERO);
                let up = self.turned * side;
                self.turned = (Quat::from_rotation_arc(up, normal * if up.dot(normal) < 0. { -1. } else { 1. }) * self.turned).normalize();
            }
        }
        self.at = next - self.turned * c.middle;
        n.place(c.id, self.at);
        n.turn(c.id, self.turned);
        n.call(h::ACTIVATE_PHYSICS, &[e]);
        n.call(h::SET_ENTITY_VELOCITY, &[e, f(self.speed.x), f(self.speed.y), f(self.speed.z)]);
        false
    }
    /// Something is right below it.
    fn rests(&self, n: &Natives, c: &Carried, ped: i32) -> bool {
        let middle = self.at + self.turned * c.middle;
        n.met(middle, middle - Vec3::Z * (flat(c.size).0 + 0.15), c.id).is_some_and(|(_, _, id)| id != ped)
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
    /// A limp body: heavy hips, and four weights on soft joints below. `strength`: what a jolt really does to the hips.
    fn hang(strength: f32, rate: f32) -> (f32, f32) {
        const PARTS: [f32; 5] = [12., 25., 8., 10., 10.];
        let start = Vec3::new(0., 0., 5.);
        let mut at: Vec<Vec3> = (0..5).map(|k| start - Vec3::Z * k as f32 * 0.3).collect();
        let mut v = vec![Vec3::ZERO; 5];
        let (mut l, mut worst, mut swing, mut last) = (Leash::default(), 0f32, 0f32, start);
        let frames = (10. * rate) as i32;
        for k in 0..frames {
            // Frames are never quite even.
            let dt = if k % 3 == 0 { 1.2 } else { 0.9 } / rate;
            let t = k as f32 / rate;
            // He walks, and tosses them up 2 m and catches them.
            let hand = start + Vec3::new(3. * t, 0., (t * 4.).sin().max(0.) * 2.);
            let jolt = l.pull(at[0], hand, (hand - last) / dt, dt);
            last = hand;
            v[0] += jolt * strength;
            for _ in 0..20 {
                let h = dt / 20.;
                for v in &mut v { v.z -= GRAVITY * h }
                for k in 1..5 {
                    let to = at[k] - at[k - 1];
                    let dir = to.normalize_or(Vec3::NEG_Z);
                    let pull = dir * ((to.length() - 0.3) * 9000. + (v[k] - v[k - 1]).dot(dir) * 250.);
                    v[k] -= pull * h / PARTS[k];
                    v[k - 1] += pull * h / PARTS[k - 1];
                }
                for (at, v) in at.iter_mut().zip(&v) { *at += *v * h }
            }
            if t > 2. {
                worst = worst.max(at[0].distance(hand));
                swing = swing.max((at[4] - at[0]).with_z(0.).length());
            }
        }
        (worst, swing)
    }
    #[test]
    fn a_limp_body_stays_in_his_hand_however_strong_a_jolt_is() {
        for rate in [30., 60., 120.] {
            for strength in [0.15, 0.4, 1., 2.5, 5.] {
                let (worst, swing) = hang(strength, rate);
                println!("{rate} frames/s, a jolt counts {strength}: at most {worst:.2} m off, limbs swing {swing:.2} m");
                assert!(worst < 1.2 && swing > 0.02, "{rate} {strength}: {worst} {swing}");
            }
        }
    }
}
