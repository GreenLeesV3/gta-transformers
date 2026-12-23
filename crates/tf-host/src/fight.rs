//! What a fight needs of both games: GTA's people and cars as the library's targets, GTA's hits on him as the original's,
//! and his blows and shots for GTA. Everything here is in GTA axes except where it says so.
use crate::abi::Target;
use crate::space;
use glam::Vec3;

/// The original's hits for what GTA does to him, from a pistol's bullet to a tank's shell.
/// They cost 7.5, 20, 50 and 125 of BumbleBee's 1500 **[measured with `tf-fight`]**; the last two throw him about.
pub const IMPACTS: [&str; 4] = ["IMPACT_PROJECTILE_MIN", "IMPACT_PROJECTILE_MED", "IMPACT_EXPLOSION_MED", "IMPACT_EXPLOSION_MAX"];
/// His fists pass 2.4 to 3.2 m above the ground: what he strikes at has to be this tall for him.
const TALL: f32 = 3.6;
/// Thinner people slip between his fists **[measured: 0.6 is missed from the side, 1.0 is not]**.
const WIDE: f32 = 1.;

/// One of GTA's people or cars near him: a circle, or a row of them along `ahead` and back.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Someone {
    pub id: i32,
    pub middle: Vec3,
    /// Half its height.
    pub half: f32,
    pub radius: f32,
    /// From the middle to the last circle's.
    pub ahead: Vec3,
    /// He cannot walk through it.
    pub solid: bool,
    /// Within reach of his fists: big enough to be struck, and he stops at it. Without that he lunges past.
    pub near: bool,
}
impl Someone {
    /// For the library, in its axes.
    pub fn targets(&self, origin: Vec3) -> impl Iterator<Item = Target> + use<> {
        let me = *self;
        let foot = me.middle.z - me.half;
        let height = if me.near { (2. * me.half).max(TALL) } else { 2. * me.half };
        let radius = if me.near { me.radius.max(WIDE) } else { me.radius };
        let steps = ((2. * me.ahead.length() / me.radius.max(0.3)).ceil() as i32).clamp(0, 8);
        (0..=steps).map(move |k| {
            let part = if steps == 0 { 0. } else { 2. * k as f32 / steps as f32 - 1. };
            let middle = (me.middle + me.ahead * part).with_z(foot + height / 2.);
            Target { id: me.id as u32, flags: 1 | if me.near || me.solid { 2 } else { 0 }, position: space::to_tf(middle - origin).to_array(), radius, half_height: height / 2., reserved: 0 }
        })
    }
}
/// How he takes something: with both hands, as a pole, or in one hand.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hold { Block = 1, Pole, Small }
/// Something within his reach. He takes it when the grab button is pressed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Offer { pub id: i32, pub hold: Hold, pub at: Vec3, pub half: f32 }
/// What he has in his hands, and where they are. None: not known yet, he is only just taking it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Load { pub id: i32, pub grip: Option<crate::parts::Pose> }
/// What GTA has to say about the fight, for one frame of the library.
#[derive(Clone, Debug, Default)]
pub struct Around {
    pub others: Vec<Someone>,
    /// What the crosshair is on, or the one he keeps his aim on.
    pub aim: Option<Vec3>,
    /// Something is there: his shots end at it.
    pub solid: bool,
    /// Whom he keeps his aim on, and whom his blows go for.
    pub lock: Option<Vec3>,
    pub strike: Option<Vec3>,
    pub offer: Option<Offer>,
    /// What he held is gone.
    pub lost: bool,
    /// Hits on him: which of `IMPACTS`, and from where.
    pub hurt: Vec<(usize, Vec3)>,
    /// Health he gets back.
    pub heal: f32,
}
/// He struck someone with his fists or feet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blow { pub id: i32, pub damage: f32, pub at: Vec3, pub from: Vec3 }
/// One of his shots went off.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blast { pub slot: usize, pub at: Vec3, pub radius: f32 }
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_long_car_is_a_row_of_circles_and_people_grow_when_struck() {
        let car = Someone { id: 4, middle: Vec3::new(10., 5., 1.), half: 0.7, radius: 1., ahead: Vec3::Y * 1.4, solid: true, near: false };
        let t: Vec<_> = car.targets(Vec3::new(10., 0., 0.)).collect();
        assert_eq!(t.len(), 4);
        assert_eq!((t[0].position, t[3].position), ([0., 1., -3.6], [0., 1., -6.4]));
        assert!(t.iter().all(|t| t.flags == 3 && t.id == 4 && t.half_height == 0.7));
        let man = Someone { ahead: Vec3::ZERO, half: 0.9, radius: 0.35, solid: false, near: true, ..car };
        let t: Vec<_> = man.targets(Vec3::ZERO).collect();
        assert_eq!((t.len(), t[0].flags, t[0].radius, t[0].half_height), (1, 3, 1., 1.8));
        assert!((t[0].position[1] - 1.9).abs() < 1e-5);
    }
}
