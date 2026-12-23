//! GTA's people and vehicles around him: who they are, that he cannot walk through them, and that none of them vanishes.
use crate::natives::{Natives, World, f, hash as h, i};
use glam::Vec3;
use std::collections::HashMap;
use tf_host::engine::Frame;
use tf_host::fight::Someone;

/// How far he can keep his aim on someone.
pub const SIGHT: f32 = 70.;
/// Known at most, and told to the library at most.
const KNOWN: usize = 64;
const TOLD: usize = 24;
/// His half width: closer to a car's side than this he touches it **[he stops at 1.85 m in the library, measured]**.
const WIDTH: f32 = 2.1;
/// People closer to his middle than this are run over.
const FEET: f32 = 1.6;
const TALL: f32 = 5.;
/// Faster than this a collision does harm (m/s).
const HARM: f32 = 8.;

#[derive(Clone, Debug)]
pub struct Near {
    pub id: i32,
    pub person: bool,
    /// Half its width, length and height.
    pub size: Vec3,
    pub at: Vec3,
    pub ahead: Vec3,
    pub away: f32,
}
impl Near {
    fn radius(&self) -> f32 { if self.person { 0.35 } else { self.size.x.clamp(0.4, 2.) } }
    /// From the middle to the last circle's.
    fn row(&self) -> Vec3 { if self.person { Vec3::ZERO } else { self.ahead * (self.size.y - self.radius()).clamp(0., 7.) } }
    /// The nearest point of its outline, on the ground plan, and how far away that is.
    pub fn edge(&self, from: Vec3) -> (Vec3, f32) {
        let row = self.row().with_z(0.);
        let k = if row.length_squared() > 1e-4 { ((from - self.at).dot(row) / row.length_squared()).clamp(-1., 1.) } else { 0. };
        let to = (self.at + row * k - from).with_z(0.);
        (to.normalize_or(Vec3::Y), to.length() - self.radius())
    }
    pub fn someone(&self, near: bool) -> Someone {
        Someone { id: self.id, middle: self.at, half: self.size.z, radius: self.radius(), ahead: self.row(), solid: !self.person, near }
    }
}
/// He ran into someone: and how fast. The fight decides what it costs.
pub struct Bump { pub id: i32, pub person: bool, pub speed: f32 }
#[derive(Default)]
pub struct Crowd {
    pub near: Vec<Near>,
    /// In his hands or just out of them: no obstacle, and nothing he runs into. The first `in_hand` are not even there for him.
    pub apart: Vec<i32>,
    pub in_hand: usize,
    looked: u32,
    /// When he last ran into each of them.
    bumped: HashMap<i32, f64>,
    vanished: u32,
    /// Held in GTA's world by us, so that they cannot vanish.
    held: Vec<i32>,
    pub notes: Vec<String>,
}
impl Crowd {
    /// Who is near, a few times a second; where they are, every frame. `own`: his own car.
    pub fn update(&mut self, n: &Natives, me: i32, own: i32, at: Vec3) {
        if self.looked % 8 == 0 { self.look(n, me, own, at) }
        self.looked = self.looked.wrapping_add(1);
        let mut gone = vec![];
        let taken = &self.apart[..self.in_hand.min(self.apart.len())];
        self.near.retain_mut(|o| {
            if taken.contains(&o.id) { return false }
            if !n.exists(o.id) {
                if o.away < 8. { gone.push((o.id, o.person, o.away)) }
                return false;
            }
            o.at = n.vector(h::GET_ENTITY_COORDS, &[i(o.id), 1]);
            o.away = o.at.distance(at);
            // Its direction matters only where he can touch it.
            if !o.person && o.away < 25. { o.ahead = n.rotation(o.id) * Vec3::Y }
            o.at.is_finite() && o.ahead.is_finite()
        });
        for (id, person, away) in gone {
            self.vanished += 1;
            self.notes.push(format!("{} {id} vanished {away:.1} m from him ({} so far)", if person { "person" } else { "vehicle" }, self.vanished));
        }
    }
    fn look(&mut self, n: &Natives, me: i32, own: i32, at: Vec3) {
        let mut found: Vec<Near> = vec![];
        for world in [World::People, World::Cars] {
            for id in n.all(world) {
                if id == me || id == own || self.apart.iter().take(self.in_hand).any(|a| *a == id) || !n.exists(id) { continue }
                let p = n.vector(h::GET_ENTITY_COORDS, &[i(id), 1]);
                let away = p.distance(at);
                if p.is_finite() && away <= SIGHT { found.push(Near { id, person: world == World::People, size: Vec3::new(0.35, 0.35, 0.9), at: p, ahead: Vec3::Y, away }) }
            }
        }
        found.sort_by(|a, b| a.away.total_cmp(&b.away));
        // Those in cars are met with their cars, and the dead do not stand in anyone's way.
        self.near = found.into_iter().filter(|o| if o.person { !n.is(h::IS_ENTITY_DEAD, &[i(o.id), 0]) && !n.is(h::IS_PED_IN_ANY_VEHICLE, &[i(o.id), 0]) } else { true }).take(KNOWN).collect();
        for o in self.near.iter_mut().filter(|o| !o.person) {
            let [low, high] = n.size(n.call(h::GET_ENTITY_MODEL, &[i(o.id)]) as u32 as u64);
            let size = (high - low) / 2.;
            o.size = if size.is_finite() && size.min_element() > 0.05 { size.min(Vec3::new(3., 9., 4.)) } else { Vec3::new(1., 2.3, 0.7) };
        }
        self.bumped.retain(|id, _| n.exists(*id));
        // Should the others go on vanishing although nothing of ours clears them away, GTA is told that they are needed.
        if self.vanished >= 3 {
            for o in self.near.iter().filter(|o| o.away < 15.) {
                if self.held.len() < 24 && !self.held.contains(&o.id) && !n.is(h::IS_ENTITY_A_MISSION_ENTITY, &[i(o.id)]) {
                    n.call(h::SET_ENTITY_AS_MISSION_ENTITY, &[i(o.id), 1, 0]);
                    self.held.push(o.id);
                }
            }
        }
        let keep: Vec<i32> = self.near.iter().filter(|o| o.away < 25.).map(|o| o.id).collect();
        self.held.retain(|id| {
            if !n.exists(*id) { return false }
            if !keep.contains(id) { n.let_go(*id) }
            keep.contains(id)
        });
    }
    /// Everything we held goes back to GTA. Safe to call twice.
    pub fn end(&mut self, n: &Natives) {
        for id in self.held.drain(..) { if n.exists(id) { n.let_go(id) } }
        self.near.clear();
    }
    /// He takes it into his hands: whoever carries it holds it in GTA's world from now on. Whether we did.
    pub fn hand_over(&mut self, id: i32) -> bool {
        let had = self.held.len();
        self.held.retain(|h| *h != id);
        self.near.retain(|o| o.id != id);
        self.held.len() < had
    }
    pub fn get(&self, id: i32) -> Option<&Near> { self.near.iter().find(|o| o.id == id) }
    /// For the library: the nearest ones, and always the two he has in mind. `near`: who has to be there for his fists.
    pub fn others(&self, minds: [Option<i32>; 2], near: impl Fn(&Near) -> bool) -> Vec<Someone> {
        let mut out: Vec<&Near> = self.near.iter().take(TOLD).collect();
        for id in minds.into_iter().flatten() { if !out.iter().any(|o| o.id == id) { out.extend(self.get(id)) } }
        out.into_iter().filter(|o| !self.apart.contains(&o.id)).map(|o| o.someone(near(o))).collect()
    }
    /// His body against theirs. The library already keeps him out of cars; here GTA's side of it: they stop at him, or are pushed.
    pub fn touch(&mut self, n: &Natives, him: &Frame, now: f64) -> Vec<Bump> {
        let mut bumps = vec![];
        let u = him.velocity.with_z(0.);
        for o in &self.near {
            if self.apart.contains(&o.id) || o.away > 14. || o.at.z - o.size.z > him.position.z + TALL || o.at.z + o.size.z < him.position.z + 0.3 { continue }
            let (to, gap) = o.edge(him.position);
            let id = i(o.id);
            let fresh = self.bumped.get(&o.id).is_none_or(|t| now - t > 1.2);
            if o.person {
                let speed = u.dot(to);
                if gap + 0.35 > FEET || speed < 1.5 || !fresh { continue }
                self.bumped.insert(o.id, now);
                // Out of his way: more to the side than ahead, or he would run into them again.
                let side = Vec3::new(-u.y, u.x, 0.).normalize_or_zero();
                let v = u * 0.8 + side * (2. + speed * 0.25) * if to.dot(side) < 0. { -1. } else { 1. } + Vec3::Z * (1.5 + speed * 0.15).min(4.);
                n.call(h::SET_PED_TO_RAGDOLL, &[id, 1500, 2500, 0, 0, 0, 0]);
                n.call(h::SET_ENTITY_VELOCITY, &[id, f(v.x), f(v.y), f(v.z)]);
                bumps.push(Bump { id: o.id, person: true, speed });
            } else if gap < WIDTH {
                let v = n.vector(h::GET_ENTITY_VELOCITY, &[id]);
                let closing = (u - v).dot(to);
                if !v.is_finite() || closing < 0.3 { continue }
                // What came at him stops dead; what he walks into gives way, big things less.
                let heavy = (o.size.x * o.size.y * o.size.z / 2.).clamp(1., 6.);
                let push = (-v.dot(to)).max(0.) + (u.dot(to).max(0.) / heavy).min(9.);
                let v = v + to * push.min(closing);
                n.call(h::SET_ENTITY_VELOCITY, &[id, f(v.x), f(v.y), f(v.z)]);
                if closing > HARM && fresh {
                    self.bumped.insert(o.id, now);
                    bumps.push(Bump { id: o.id, person: false, speed: closing });
                }
            }
        }
        bumps
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_edge_of_a_car_is_its_side_or_its_nose() {
        let car = Near { id: 1, person: false, size: Vec3::new(1., 2.4, 0.7), at: Vec3::ZERO, ahead: Vec3::Y, away: 0. };
        let (to, gap) = car.edge(Vec3::new(4., 1., 0.));
        assert!(to.distance(Vec3::NEG_X) < 1e-4 && (gap - 3.).abs() < 1e-4);
        let (to, gap) = car.edge(Vec3::new(0., -5., 0.));
        assert!(to.distance(Vec3::Y) < 1e-4 && (gap - 2.6).abs() < 1e-4);
        assert_eq!(car.someone(false).targets(Vec3::ZERO).count(), 4);
    }
}
