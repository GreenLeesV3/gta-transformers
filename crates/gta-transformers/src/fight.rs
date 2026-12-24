//! The fight between the two games. GTA's people and cars are his targets. His shots are the original's, seen and heard as there; where one
//! goes off, GTA gets an unseen bullet or explosion in the player's name, so walls, blood and the police follow GTA's rules.
//! What GTA does to the hidden player at his feet is passed on to him.
use crate::config::Config;
use crate::crowd::{Crowd, Near, SIGHT};
use crate::grab::Grab;
use crate::natives::{Natives, b, f, hash as h, i, joaat};
use glam::{Vec3, Vec3Swizzles};
use tf_host::abi::{Input, button};
use tf_host::body::Body;
use tf_host::engine::{Form, Frame, View};
use tf_host::fight::{Around, Blast};

/// The player's health while he is hidden: no single hit may kill him, and every frame he gets it back.
const PLENTY: i32 = 20_000;
/// How far his fists reach in one leap **[he strikes someone 12 m away within 0.5 s, measured]**.
const REACH: f32 = 13.;
/// A lock is given up this far away.
const LOST: f32 = SIGHT + 10.;
/// His gun's shots reach no further than this around the place they hit. The original's Starscream has 7.5 m, too many bystanders in GTA's streets.
const SPLASH: f32 = 2.5;
/// What an explosion beside the car counts for.
const BLAST: f32 = 300.;
/// Seconds before he can be thrown off his feet again **[he lies for 1.5 to 2.6 s, measured]**.
const BETWEEN_THROWS: f64 = 5.;
/// GTA's numbers for its crimes.
const ASSAULT: u64 = 13;
/// The unseen bullets of his gun: whose rules they follow, and what one takes from a person **[guessed]**.
const BULLET: &str = "WEAPON_COMBATMG";
const BULLET_DAMAGE: i32 = 75;

/// How the player was, to be given back.
struct Before { health: i32, most: i32, armour: i32 }
pub struct Fight {
    on: bool,
    body: Body,
    before: Option<Before>,
    /// The health GTA lets him have: what is missing from it was a hit.
    full: i32,
    asked: bool,
    pub crowd: Crowd,
    grab: Grab,
    /// Where a throw would go, and how that place moves.
    goal: (Vec3, Vec3),
    /// Whom he keeps his aim on, until the key is pressed again; and whom his blows go for.
    lock: Option<i32>,
    strike: Option<i32>,
    held: u32,
    /// Who has hurt him lately, and when.
    enemies: Vec<(i32, f64)>,
    /// Hits for the library's next frame.
    hurt: Vec<(usize, Vec3)>,
    /// When he last struck, fired, was hit, was thrown, and was reported (GTA time).
    struck: f64,
    fired: f64,
    hit: f64,
    thrown: f64,
    blast: f64,
    reported: f64,
    /// The crosshair is on someone.
    on_someone: bool,
    aim: bool,
    /// Health as shown, 0 to 1.
    bar: f32,
    /// For the log.
    pub notes: Vec<String>,
}
/// What GTA's damage in one frame means to him: an index into `IMPACTS`.
/// A pistol costs the player about 25, a sniper's rifle over 100, an explosion some hundreds **[guessed; the log shows the real ones]**.
fn impact(lost: f32) -> Option<usize> {
    match lost { l if l < 2. => None, l if l <= 70. => Some(0), l if l <= 160. => Some(1), l if l <= 600. => Some(2), _ => Some(3) }
}
impl Fight {
    /// `parts`: his own, which are objects of GTA's too.
    pub fn new(n: &Natives, config: &Config, ped: i32, parts: impl Iterator<Item = i32>, now: f64) -> Self {
        let p = i(ped);
        let mut me = Self {
            on: config.fight, body: config.body, before: None, full: 0, asked: false, crowd: Crowd::of(config.body), grab: Grab::new(parts), goal: (Vec3::ZERO, Vec3::ZERO), lock: None, strike: None, held: 0, enemies: vec![], hurt: vec![],
            struck: -9., fired: -9., hit: now, thrown: -9., blast: -9., reported: -9., on_someone: false, aim: false, bar: 1., notes: vec![],
        };
        if !me.on { return me }
        me.before = Some(Before { health: n.call(h::GET_ENTITY_HEALTH, &[p]), most: n.call(h::GET_PED_MAX_HEALTH, &[p]), armour: n.call(h::GET_PED_ARMOUR, &[p]) });
        n.call(h::SET_PED_MAX_HEALTH, &[p, i(PLENTY)]);
        me.refill(n, ped);
        if me.full < 1000 { me.notes.push(format!("GTA lets the player have only {} health", me.full)) }
        // Armour would hide what hits him.
        n.call(h::SET_PED_ARMOUR, &[p, 0]);
        n.call(h::SET_PED_SUFFERS_CRITICAL_HITS, &[p, 0]);
        // Fire, fists, steam and water are nothing to him.
        n.call(h::SET_ENTITY_PROOFS, &[p, 0, 1, 0, 0, 1, 1, 0, 1]);
        me
    }
    fn refill(&mut self, n: &Natives, ped: i32) {
        n.call(h::SET_ENTITY_HEALTH, &[i(ped), i(PLENTY), 0, 0]);
        self.full = n.call(h::GET_ENTITY_HEALTH, &[i(ped)]);
    }
    pub fn on(&self) -> bool { self.on }
    /// The player as he was. Safe to call at any time, and twice.
    pub fn end(&mut self, n: &Natives, ped: i32) {
        self.grab.end(n);
        self.crowd.end(n);
        if std::mem::take(&mut self.asked) { n.call(h::REMOVE_WEAPON_ASSET, &[joaat(BULLET)]); }
        let Some(was) = self.before.take() else { return };
        let p = i(ped);
        if !n.exists(ped) { return }
        n.call(h::SET_ENTITY_PROOFS, &[p, 0, 0, 0, 0, 0, 0, 0, 0]);
        n.call(h::SET_PED_SUFFERS_CRITICAL_HITS, &[p, 1]);
        n.call(h::SET_PED_MAX_HEALTH, &[p, i(was.most.max(100))]);
        if n.is(h::IS_ENTITY_DEAD, &[p, 0]) { return }
        n.call(h::SET_ENTITY_HEALTH, &[p, i(was.health.max(101)), 0, 0]);
        n.call(h::SET_PED_ARMOUR, &[p, i(was.armour)]);
    }
    /// Whom a new lock takes, never through a wall. Who is right under the crosshair comes first, near or far. Otherwise those close by, those who
    /// shoot at him, and an empty car last **[before, 5 of 11 locks in the game went 50 to 68 m off, and 3 were undone at once]**.
    fn pick(&self, n: &Natives, ped: i32, at: Vec3, view: &View, now: f64) -> Option<i32> {
        let mut found: Vec<(f32, &Near)> = self.crowd.near.iter().filter_map(|o| {
            let away = o.at.distance(at);
            // As seen from him, so that nobody between him and the camera counts.
            let off = view.forward.angle_between(o.at - view.eye);
            let ahead = (o.at - at).dot(view.forward) > -1.;
            (away < SIGHT && ahead && off < 0.6 && !n.is(h::IS_ENTITY_DEAD, &[i(o.id), 0])).then(|| {
                let mut score = if off < 0.05 { off - 0.2 + away * 0.002 } else { off + away * 0.014 };
                if self.enemies.iter().any(|(id, t)| *id == o.id && now - t < 10.) { score -= 0.3 }
                if !o.person && n.is(h::IS_VEHICLE_SEAT_FREE, &[i(o.id), i(-1), 0]) { score += 0.4 }
                (score, o)
            })
        }).collect();
        found.sort_by(|a, b| a.0.total_cmp(&b.0));
        let head = at + Vec3::Z * self.body.tall * 0.8;
        found.iter().take(6).find(|(_, o)| n.seen(head, o.at + Vec3::Z * 0.3, ped).is_none_or(|(p, id)| id == o.id || p.distance(o.at) < o.size.max_element() + 1.)).map(|(_, o)| o.id)
    }
    /// Whom a blow is meant for: the nearest one where he is told to go, or where he looks.
    fn before_him(&self, n: &Natives, at: &Frame, view: &View, input: &Input) -> Option<i32> {
        let ahead = toward(at, view, input);
        self.crowd.near.iter().filter_map(|o| {
            let to = (o.at - at.position).with_z(0.);
            let away = to.length();
            let off = to.normalize_or(ahead).dot(ahead);
            // Close by, all around him but the back; farther off only what is ahead.
            let there = away < REACH && (o.at.z - at.position.z).abs() < 5. && off > if away < 5. { -0.2 } else { 0.35 };
            (there && !n.is(h::IS_ENTITY_DEAD, &[i(o.id), 0])).then_some((away * (1.6 - 0.6 * off) + if o.person { 0. } else { 2. }, o.id))
        }).min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, id)| id)
    }
    /// `own` is his own car, driven or hidden, 0 for none; `car` the same while he drives it.
    /// Before the library is asked for more: who is there, what the crosshair is on, and what GTA has done to him.
    #[allow(clippy::too_many_arguments)]
    pub fn before(&mut self, n: &Natives, ped: i32, own: i32, car: Option<i32>, at: &Frame, view: &View, distance: f32, input: &Input, now: f64, dt: f32) -> Around {
        // As a car GTA drives him, and nothing of this is needed.
        if car.is_some() {
            (self.aim, self.on_someone, self.lock, self.strike) = (false, false, None, None);
            self.crowd.near.clear();
            if self.on { self.suffer(n, ped, car, at, now) }
            return Around { heal: self.heal(at, now, dt), ..Default::default() };
        }
        (self.crowd.apart, self.crowd.in_hand) = (self.grab.apart(), usize::from(self.grab.carries()));
        self.crowd.update(n, ped, own, at.position);
        for bump in self.crowd.touch(n, at, now) { self.bump(n, ped, bump, at, now) }
        self.notes.append(&mut self.crowd.notes);
        if !self.on { return Around { others: self.crowd.others([None; 2], |_| false), ..Default::default() } }
        if !n.is(h::HAS_WEAPON_ASSET_LOADED, &[joaat(BULLET)]) {
            self.asked = true;
            n.call(h::REQUEST_WEAPON_ASSET, &[joaat(BULLET), 31, 0]);
        }
        self.suffer(n, ped, car, at, now);
        let mut around = Around { heal: self.heal(at, now, dt), ..Default::default() };
        let pressed = input.buttons & !self.held;
        self.held = input.buttons;
        let there = |id: &i32| self.crowd.get(*id).is_some_and(|o| o.at.distance(at.position) < LOST) && !n.is(h::IS_ENTITY_DEAD, &[i(*id), 0]);
        let mut lock = self.lock.filter(there);
        if self.lock.is_some() && lock.is_none() { self.notes.push("he lets go: the one he was locked on is dead, gone or too far".into()) }
        if pressed & button::L1 != 0 && at.form != Form::Vehicle {
            lock = if lock.is_some() { None } else { self.pick(n, ped, at.position, view, now) };
            self.notes.push(match lock { Some(id) => { let o = self.crowd.get(id); format!("locked on {} {id}, {:.0} m away", if o.is_some_and(|o| o.person) { "person" } else { "vehicle" }, o.map_or(0., |o| o.at.distance(at.position))) }, None if self.lock.is_some() => "the lock is off".into(), None => format!("nobody to lock on, {} known", self.crowd.near.len()) });
        }
        self.lock = lock;
        if input.buttons & button::ATTACK != 0 { self.struck = now }
        let carries = self.grab.carries();
        if input.buttons & (button::R1 | button::R2) != 0 && !carries { self.fired = now }
        self.aim = now - self.fired < 1.2;
        // With his hands full he strikes only if it is a post.
        let striking = now - self.struck < 1. && (!carries || self.grab.swings());
        around.lost = self.grab.lost();
        around.offer = self.grab.offer(n, ped, &self.crowd, at, toward(at, view, input));
        // Whom a blow goes for is decided when it begins, and stays.
        self.strike = if !striking { None } else {
            let close = |id: &i32| self.crowd.get(*id).is_some_and(|o| o.at.distance(at.position) < REACH + 3.);
            lock.filter(close).or(self.strike.filter(there).filter(close).filter(|_| pressed & button::ATTACK == 0)).or_else(|| self.before_him(n, at, view, input))
        };
        around.strike = self.strike.and_then(|id| self.crowd.get(id)).map(|o| o.at);
        around.others = self.crowd.others([self.lock, self.strike], |o| striking && o.at.distance(at.position) < REACH);
        if let Some(o) = lock.and_then(|id| self.crowd.get(id)) {
            // Where it will be when the shot arrives.
            let flight = self.body.shots[usize::from(input.buttons & button::R1 != 0)];
            let v = n.vector(h::GET_ENTITY_VELOCITY, &[i(o.id)]);
            self.goal = (o.at, if v.is_finite() { v } else { Vec3::ZERO });
            let to = o.at + if v.is_finite() { v * (o.at.distance(at.position) / flight).min(1.5) } else { Vec3::ZERO };
            (around.aim, around.lock, self.on_someone) = (Some(to), Some(to), true);
            return around;
        }
        // From beside him on: what stands between him and the camera is not meant.
        let (from, to) = (view.eye + view.forward * distance, view.eye + view.forward * 300.);
        let seen = if self.aim || carries { n.seen(from, to, ped) } else { None };
        self.on_someone = seen.is_some_and(|(_, id)| id != 0 && (n.is(h::IS_ENTITY_A_PED, &[i(id)]) || n.is(h::IS_ENTITY_A_VEHICLE, &[i(id)])));
        self.goal = (seen.map_or(to, |(p, _)| p), Vec3::ZERO);
        (around.aim, around.solid) = (Some(seen.map_or(to, |(p, _)| p)), seen.is_some());
        around
    }
    fn heal(&self, at: &Frame, now: f64, dt: f32) -> f32 {
        if self.on && now - self.hit > 8. && at.health < at.full && !at.dead { at.full * 0.04 * dt } else { 0. }
    }
    /// The one he keeps his aim on, for the camera.
    pub fn locked(&self) -> Option<Vec3> { self.lock.and_then(|id| self.crowd.get(id)).map(|o| o.at) }
    /// He ran into someone. The pushing is done; at speed it hurts.
    fn bump(&mut self, n: &Natives, ped: i32, bump: crate::crowd::Bump, at: &Frame, now: f64) {
        self.notes.push(format!("he runs into {} {} at {:.0} m/s", if bump.person { "person" } else { "vehicle" }, bump.id, bump.speed));
        if !self.on { return }
        let id = i(bump.id);
        if bump.person {
            if bump.speed < 6. { return }
            n.call(h::SET_ENTITY_HEALTH, &[id, i((n.call(h::GET_ENTITY_HEALTH, &[id]) - (bump.speed * 5.) as i32).max(0)), i(ped), 0]);
        } else {
            let p = n.vector(h::GET_ENTITY_COORDS, &[id, 1]);
            let side = (n.rotation(bump.id).inverse() * (at.position.with_z(p.z) - p)).clamp(Vec3::splat(-2.5), Vec3::splat(2.5));
            n.call(h::SET_VEHICLE_DAMAGE, &[id, f(side.x), f(side.y), f(side.z), f(bump.speed * 25.), f(300.), 1]);
        }
        self.report(n, now);
    }
    /// The police hear of it, now and then.
    fn report(&mut self, n: &Natives, now: f64) {
        let player = n.call(h::PLAYER_ID, &[]) as u32 as u64;
        if now - self.reported > 4. && n.call(h::GET_PLAYER_WANTED_LEVEL, &[player]) == 0 {
            self.reported = now;
            n.call(h::REPORT_CRIME, &[player, ASSAULT, i(n.call(h::GET_WANTED_LEVEL_THRESHOLD, &[1]))]);
        }
    }
    /// Hits on him for the library, once.
    pub fn hits(&mut self) -> Vec<(usize, Vec3)> { std::mem::take(&mut self.hurt) }
    fn suffer(&mut self, n: &Natives, ped: i32, car: Option<i32>, at: &Frame, now: f64) {
        let p = i(ped);
        let mut lost = (self.full - n.call(h::GET_ENTITY_HEALTH, &[p])).max(0) as f32;
        if lost > 0. {
            self.refill(n, ped);
            n.call(h::STOP_ENTITY_FIRE, &[p]);
        }
        let mut victim = ped;
        if let Some(c) = car.filter(|c| n.exists(*c)) {
            let left = n.float(h::GET_VEHICLE_BODY_HEALTH, &[i(c)]).min(n.float(h::GET_VEHICLE_ENGINE_HEALTH, &[i(c)]));
            if left.is_finite() && left < 999. {
                if lost < 1000. - left { (lost, victim) = (1000. - left, c) }
                for (what, full) in [(h::SET_VEHICLE_BODY_HEALTH, 1000.), (h::SET_VEHICLE_ENGINE_HEALTH, 1000.), (h::SET_VEHICLE_PETROL_TANK_HEALTH, 1000.)] { n.call(what, &[i(c), f(full)]); }
            }
        }
        let o = at.position + Vec3::Z;
        let near = [i(-1), f(o.x), f(o.y), f(o.z), f(9.)];
        let blast = n.is(h::IS_EXPLOSION_IN_SPHERE, &near);
        // Nothing of an explosion reaches a player inside his car.
        if blast && car.is_some() && now - self.blast > 1. { (lost, self.blast) = (lost.max(BLAST), now) }
        let Some(mut kind) = impact(lost) else { return };
        let own = blast && n.call(h::GET_OWNER_OF_EXPLOSION_IN_SPHERE, &near) == ped;
        let by = self.crowd.near.iter().find(|o| n.exists(o.id) && n.is(h::HAS_ENTITY_BEEN_DAMAGED_BY_ENTITY, &[i(victim), i(o.id), 1])).map(|o| o.id);
        n.call(h::CLEAR_ENTITY_LAST_DAMAGE_ENTITY, &[i(victim)]);
        if let Some(b) = by { self.enemies.retain(|(id, t)| *id != b && now - t < 10.); self.enemies.push((b, now)) }
        self.notes.push(format!("GTA hit him for {lost:.0} (by {}{}{}): {}; health {:.0}, {}", by.map_or("someone unseen".into(), |b| format!("{b}")), if blast { ", an explosion" } else { "" }, if own { " of his own, which does not count" } else { "" }, tf_host::fight::IMPACTS[kind], at.health, at.phase));
        if own { return }
        // Thrown about again and again he could do nothing more: in between it only costs him as much.
        // And while he is thrown the original spares him: the last hit must not be such a one, or he would never fall.
        let mut times = 1;
        if kind >= 2 {
            if now - self.thrown < BETWEEN_THROWS || at.health < at.full * 0.02 { (times, kind) = (if kind == 2 { 2 } else { 6 }, 1) } else { self.thrown = now }
        }
        let from = by.map_or(at.position + facing(at) * 8., |b| n.vector(h::GET_ENTITY_COORDS, &[i(b), 1])) + Vec3::Z;
        self.hit = now;
        for _ in 0..times { if self.hurt.len() < 12 { self.hurt.push((kind, from)) } }
    }
    /// The picture has come to what he did in this frame: now it happens in GTA.
    pub fn after(&mut self, n: &Natives, ped: i32, frame: &Frame, shift: Vec3, now: f64) {
        if !self.on { return }
        for (_, thrown) in &frame.released { self.grab.release(n, frame, thrown.then_some(self.goal)) }
        // The pellets of one shot go off together: GTA gets one explosion for those close to each other.
        let mut bangs: Vec<(Vec3, f32, u32)> = vec![];
        for blast in &frame.blasts {
            let p = blast.at + shift;
            if !p.is_finite() { continue }
            if blast.slot == 0 { self.bullet(n, ped, *blast, frame, p); continue }
            match bangs.iter_mut().find(|b| b.0.distance(p) < blast.radius) { Some(b) => b.2 += 1, None => bangs.push((p, blast.radius, 1)) }
        }
        let (kind, strength) = self.body.blast;
        for (p, _, pellets) in bangs.into_iter().take(6) {
            n.call(h::ADD_OWNED_EXPLOSION, &[i(ped), f(p.x), f(p.y), f(p.z), kind, f((strength + (pellets - 1) as f32 * 0.12).min(1.)), b(false), b(true), f(0.)]);
        }
        for blow in &frame.blows {
            if !n.exists(blow.id) || blow.id == ped { continue }
            let id = i(blow.id);
            let middle = n.vector(h::GET_ENTITY_COORDS, &[id, 1]);
            let away = (middle - frame.position).xy().normalize_or_zero().extend(0.);
            self.notes.push(format!("he strikes {} for {:.0}", blow.id, blow.damage));
            if n.is(h::IS_ENTITY_A_PED, &[id]) {
                if n.is(h::IS_ENTITY_DEAD, &[id, 0]) { continue }
                let left = n.call(h::GET_ENTITY_HEALTH, &[id]) - (blow.damage * 3.) as i32;
                let v = away * 9. + Vec3::Z * 4.;
                n.call(h::SET_PED_TO_RAGDOLL, &[id, 2500, 4000, 0, 0, 0, 0]);
                n.call(h::SET_ENTITY_VELOCITY, &[id, f(v.x), f(v.y), f(v.z)]);
                n.call(h::SET_ENTITY_HEALTH, &[id, i(left.max(0)), i(ped), 0]);
            } else if n.is(h::IS_ENTITY_A_VEHICLE, &[id]) {
                // Where he hit it, seen from the car; the dent goes in from there.
                let at = (n.rotation(blow.id).inverse() * (blow.at - middle)).clamp(Vec3::splat(-2.5), Vec3::splat(2.5));
                n.call(h::SET_VEHICLE_DAMAGE, &[id, f(at.x), f(at.y), f(at.z), f(blow.damage * 12.), f(300.), 1]);
                let engine = n.float(h::GET_VEHICLE_ENGINE_HEALTH, &[id]) - blow.damage * 5.;
                // Below zero it burns, and GTA lets it blow up in the end.
                if engine.is_finite() { n.call(h::SET_VEHICLE_ENGINE_HEALTH, &[id, f(engine.max(-200.))]); }
                let v = n.vector(h::GET_ENTITY_VELOCITY, &[id]) + away * 7. + Vec3::Z * 2.;
                n.call(h::SET_ENTITY_VELOCITY, &[id, f(v.x), f(v.y), f(v.z)]);
            } else { continue }
            self.report(n, now);
        }
    }
    /// One round of his gun has gone off at `p`: everyone within its reach gets a bullet, or else whatever is there.
    fn bullet(&mut self, n: &Natives, ped: i32, blast: Blast, frame: &Frame, p: Vec3) {
        if !n.is(h::HAS_WEAPON_ASSET_LOADED, &[joaat(BULLET)]) { return }
        let shoot = |from: Vec3, to: Vec3| { n.call(h::SHOOT_SINGLE_BULLET_BETWEEN_COORDS, &[f(from.x), f(from.y), f(from.z), f(to.x), f(to.y), f(to.z), i(BULLET_DAMAGE), 1, joaat(BULLET), i(ped), b(false), b(true), f(-1.)]); };
        let mut hit = 0;
        for o in &self.crowd.near {
            let reach = blast.radius.min(SPLASH) + o.size.x;
            if hit == 3 || o.at.distance(p) > reach + o.size.y || !n.exists(o.id) { continue }
            let now = n.vector(h::GET_ENTITY_COORDS, &[i(o.id), 1]);
            // From just outside of it, from where the shot went off.
            let from = now + (p - now).normalize_or(Vec3::Z) * (o.size.length() + 0.6);
            if o.person && now.distance(p) > reach { continue }
            shoot(from, now);
            hit += 1;
        }
        if hit == 0 {
            let along = (p - frame.position - Vec3::Z * 3.).normalize_or(Vec3::NEG_Z);
            shoot(p - along * 1.5, p + along * 1.5);
        }
    }
    /// Every frame, once he has his place: what he holds goes along.
    pub fn carry(&mut self, n: &Natives, ped: i32, frame: &Frame, shift: Vec3, now: f64, dt: f32) {
        if !self.on { return }
        self.grab.carry(n, ped, &mut self.crowd, frame, shift, dt);
        self.notes.append(&mut self.grab.notes);
        if std::mem::take(&mut self.grab.crime) { self.report(n, now) }
    }
    /// Whether the camera should look past his shoulder.
    pub fn aiming(&self) -> bool { self.aim }
    /// His health, and the crosshair while he aims.
    pub fn draw(&mut self, n: &Natives, frame: &Frame, dt: f32) {
        if !self.on || frame.full <= 0. { return }
        let part = (frame.health / frame.full).clamp(0., 1.);
        self.bar += (part - self.bar) * (1. - (-8. * dt).exp());
        let rect = |x: f32, y: f32, w: f32, t: f32, [r, g, bl, a]: [u64; 4]| { n.call(h::DRAW_RECT, &[f(x), f(y), f(w), f(t), r, g, bl, a, b(false)]); };
        let (wide, left, y) = (0.16, 0.42, 0.962);
        rect(0.5, y, wide + 0.004, 0.015, [0, 0, 0, 130]);
        rect(left + wide * self.bar / 2., y, wide * self.bar, 0.008, if part > 0.25 { [225, 170, 40, 210] } else { [200, 60, 45, 210] });
        // Four corners around the one he is locked on.
        if let Some(o) = self.lock.and_then(|id| self.crowd.get(id)) && let Some([x, y]) = n.on_screen(o.at) {
            let size = (o.size.max_element().min(2.5) * 0.9 / o.at.distance(frame.position).max(4.) + 0.012).min(0.12);
            for (sx, sy) in [(-1., -1.), (1., -1.), (-1., 1.), (1., 1.)] {
                let (cx, cy, long) = (x + sx * size * 0.56, y + sy * size, size * 0.4);
                rect(cx - sx * long * 0.28, cy, long * 0.56, 0.0028, [225, 170, 40, 220]);
                rect(cx, cy - sy * long * 0.5, 0.0016, long, [225, 170, 40, 220]);
            }
        } else if self.aim || self.grab.carries() {
            rect(0.5, 0.5, 0.0036, 0.0064, [0, 0, 0, 150]);
            rect(0.5, 0.5, 0.0021, 0.0037, if self.on_someone { [215, 70, 55, 230] } else { [225, 225, 225, 230] });
        }
    }
}
/// Where he is told to go, or else where he looks.
fn toward(at: &Frame, view: &View, input: &Input) -> Vec3 {
    let forward = view.forward.with_z(0.).normalize_or(Vec3::Y);
    let [x, y] = input.left;
    let wish = Vec3::new(forward.y, -forward.x, 0.) * x + forward * y;
    if wish.length() > 0.3 { wish.normalize() } else { facing(at) }
}
fn facing(at: &Frame) -> Vec3 { Vec3::new(-at.heading.to_radians().sin(), at.heading.to_radians().cos(), 0.) }
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_harder_gta_hits_the_harder_he_is_hit() {
        assert_eq!([0., 1.9, 25., 100., 300., 5000.].map(impact), [None, None, Some(0), Some(1), Some(2), Some(3)]);
    }
}
