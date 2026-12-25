//! One rotor at a time. The original changes a helicopter without one: his blades spread and are gone, and on the way back they are only there again,
//! spread, a moment after he stands; then he folds them. GTA's rotor sits on the hub that turns meanwhile, so the way there is whole.
//! On the way back his own blades take over from it as soon as the part they are hinged to is there, and run down until the original has them.
use crate::parts::Pose;
use glam::{Quat, Vec3};

/// From GTA's rotor to his own blades, in seconds **[measured: 0.87]**, and how far they still turn: as fast at first as the hub does.
const RUNS_DOWN: f32 = 0.85;
const TURNS: f32 = 3.7;
/// Longer than that they are not held for him.
const LATE: f32 = 2.5;

pub struct Rotor {
    /// The part with GTA's rotor on it, the one his blades are hinged to, and his blades.
    rotor: u32,
    hub: u32,
    blades: Vec<u32>,
    /// His blades when spread, as the hub has them: how they were last on the way to the vehicle.
    spread: Vec<(u32, Pose)>,
    /// He was the vehicle last; for how long the hub has been there since.
    back: bool,
    since: f32,
}
impl Rotor {
    /// `names`: the rotor, the hub, the blades. `None` for one without.
    pub fn new(names: &[String], place: impl Fn(&str) -> Option<u32>) -> Option<Self> {
        let [rotor, hub, blades @ ..] = names else { return None };
        let blades: Vec<u32> = blades.iter().filter_map(|n| place(n)).collect();
        (!blades.is_empty()).then_some(Self { rotor: place(rotor)?, hub: place(hub)?, blades, spread: vec![], back: false, since: 0. })
    }
    /// Every frame.
    pub fn turn(&mut self, parts: &mut Vec<(u32, Pose)>, dt: f32, changing: bool, vehicle: bool) {
        let hub = parts.iter().find(|p| p.0 == self.hub).map(|p| p.1);
        if parts.iter().any(|p| self.blades.contains(&p.0)) {
            (self.back, self.since) = (false, 0.);
            if changing && let Some(hub) = hub {
                let to = hub.rotation.inverse();
                self.spread = parts.iter().filter(|p| self.blades.contains(&p.0)).map(|(b, p)| (*b, Pose { position: to * (p.position - hub.position), rotation: (to * p.rotation).normalize() })).collect();
            }
            return;
        }
        if vehicle { (self.back, self.since) = (true, 0.); return }
        let Some(hub) = hub.filter(|_| self.back && !self.spread.is_empty() && self.since < LATE) else { return };
        let left = (1. - self.since / RUNS_DOWN).max(0.);
        self.since += dt;
        parts.retain(|p| p.0 != self.rotor);
        // The hub's own axle is its Y.
        let turned = (hub.rotation * Quat::from_axis_angle(Vec3::Y, TURNS * left * left)).normalize();
        parts.extend(self.spread.iter().map(|(b, p)| (*b, Pose { position: hub.position + turned * p.position, rotation: (turned * p.rotation).normalize() })));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const DT: f32 = 1. / 30.;
    fn pose(x: f32, turned: f32) -> Pose { Pose { position: Vec3::X * x, rotation: Quat::from_rotation_y(turned) } }
    /// There: blade 2 spreads over 20 frames, then the rotor; back: the rotor for 5 frames, the hub too for 20, he stands without for 10, then has them.
    fn change(r: &mut Rotor, moved: f32) -> Vec<Vec<(u32, Pose)>> {
        let mut all = vec![];
        let mut show = |mut parts: Vec<(u32, Pose)>, changing, vehicle| { r.turn(&mut parts, DT, changing, vehicle); all.push(parts) };
        let (hub, rotor) = ((1, pose(moved, 0.)), (0, pose(moved, 0.)));
        for k in 0..20 { show(vec![hub, (2, pose(moved + 1., k as f32 * 0.1))], true, false) }
        for _ in 0..10 { show(vec![hub, rotor], true, false) }
        for _ in 0..5 { show(vec![(7, pose(0., 0.))], false, true) }
        for _ in 0..5 { show(vec![rotor], true, false) }
        for _ in 0..20 { show(vec![hub, rotor], true, false) }
        for _ in 0..10 { show(vec![hub], false, false) }
        for _ in 0..3 { show(vec![hub, (2, pose(moved + 1., 1.9))], false, false) }
        all
    }
    #[test]
    fn there_is_always_one_rotor_and_it_runs_down() {
        let names = ["rotor", "hub", "blade", "not in the pack"].map(String::from);
        let place = |n: &str| ["rotor", "hub", "blade"].iter().position(|m| *m == n).map(|k| k as u32);
        let mut r = Rotor::new(&names, place).unwrap();
        for moved in [0., 5.] {
            let all = change(&mut r, moved);
            for (k, parts) in all.iter().enumerate().filter(|(k, _)| !(30..35).contains(k)) {
                assert_eq!(parts.iter().filter(|p| p.0 == 0 || p.0 == 2).count(), 1, "frame {k}");
            }
            let blade = |k: usize| all[k].iter().find(|p| p.0 == 2).map(|p| p.1);
            // On the way there nothing is changed; on the way back it takes over at once, slows down and ends as he then has it.
            assert!(all[25].iter().any(|p| p.0 == 0) && blade(39).is_none());
            let step = |k: usize| blade(k).unwrap().rotation.angle_between(blade(k + 1).unwrap().rotation);
            assert!(step(40) > 0.2 && (40..68).all(|k| step(k + 1) <= step(k) + 2e-3) && step(69) < 1e-2, "{} {}", step(40), step(69));
            assert!((40..70).all(|k| (blade(k).unwrap().position.distance(Vec3::X * moved) - 1.).abs() < 1e-3));
        }
        // He was never the vehicle: nothing is his but what the original shows.
        let mut parts = vec![(1, pose(0., 0.))];
        r.turn(&mut parts, DT, false, false);
        assert_eq!(parts.len(), 1);
        assert!(Rotor::new(&[], place).is_none() && Rotor::new(&["x", "hub", "blade"].map(String::from), place).is_none());
    }
}
