//! The camera behind him: turned by mouse or stick, comes round behind a driving car, stays out of walls.
use crate::natives::{Natives, f, hash as h, i};
use glam::Vec3;
use tf_host::body::Body;
use tf_host::engine::{Form, Frame, View};

const FOV: f32 = 55.;
/// Seconds from one camera to the other.
pub const LENT: f32 = 0.45;
/// How far past his shoulder it looks when he aims, and how much closer it comes; for a robot of BumbleBee's size.
const SHOULDER: f32 = 2.6;
const CLOSER: f32 = 4.;
pub struct Camera {
    pub id: i32,
    /// Radians, GTA's directions: 0 looks north, turning left is positive.
    yaw: f32,
    pitch: f32,
    /// Seconds since the player last turned it.
    still: f32,
    focus: Vec3,
    distance: f32,
    /// The part of the distance that is free of walls.
    free: f32,
    /// Seconds something has been in the way.
    hidden: f32,
    /// 1 when he aims: closer, and past his shoulder, or he would stand in his own way.
    aim: f32,
    /// How far it stands to the side now.
    side: f32,
    pub view: View,
    /// What to look at above his feet, and from how far: as the robot, and as the vehicle.
    seen: [(f32, f32); 2],
    /// How much bigger than BumbleBee he is.
    size: f32,
}
impl Camera {
    pub fn new(yaw: f32, at: &Frame, body: &Body) -> Self {
        let (up, distance) = body.seen[usize::from(at.form == Form::Vehicle)];
        let mut c = Self { id: 0, yaw, pitch: -0.15, still: 0., focus: at.position + Vec3::Z * up, distance, free: 1., hidden: 0., aim: 0., side: 0., view: View { eye: Vec3::ZERO, forward: Vec3::Y, fov: vertical() }, seen: body.seen, size: body.tall / Body::default().tall };
        c.look();
        c
    }
    fn look(&mut self) {
        let forward = Vec3::new(-self.yaw.sin() * self.pitch.cos(), self.yaw.cos() * self.pitch.cos(), self.pitch.sin());
        let right = Vec3::new(self.yaw.cos(), self.yaw.sin(), 0.);
        self.view = View { eye: self.focus + right * self.side - forward * self.distance * self.free, forward, fov: vertical() };
    }
    /// How far ahead of the camera he is.
    pub fn to_him(&self) -> f32 { self.distance * self.free }
    /// `turn` in radians: to the right, and up.
    pub fn update(&mut self, n: &Natives, dt: f32, turn: [f32; 2], at: &Frame, ped: i32, aims: bool, lock: Option<Vec3>) {
        let ease = |rate: f32| 1. - (-rate * dt).exp();
        self.yaw -= turn[0];
        self.pitch = (self.pitch + turn[1]).clamp(-1.2, 0.9);
        self.still = if turn[0].abs() + turn[1].abs() > 1e-4 { 0. } else { self.still + dt };
        let speed = at.velocity.truncate().length();
        if at.form == Form::Vehicle && speed > 4. && self.still > 1.2 {
            // Round behind the way it moves, unless it rolls backwards.
            let forward = Vec3::new(-at.heading.to_radians().sin(), at.heading.to_radians().cos(), 0.);
            if at.velocity.dot(forward) > 0. {
                self.yaw += wrap(at.heading.to_radians() - self.yaw) * ease(2.2);
                self.pitch += (-0.15 - self.pitch) * ease(1.2);
            }
        }
        // The one he is locked on stays in the picture, somewhat above the middle of it.
        if let Some(to) = lock.map(|l| l - self.focus).filter(|t| t.truncate().length() > 2.5) {
            let pull = ease(6. * (self.still / 0.4).min(1.));
            self.yaw += wrap((-to.x).atan2(to.y) - self.yaw) * pull;
            self.pitch += ((to.z.atan2(to.truncate().length()) - 0.06).clamp(-0.6, 0.6) - self.pitch) * pull;
        }
        self.yaw = wrap(self.yaw);
        let (up, distance) = self.seen[usize::from(at.form == Form::Vehicle)];
        self.aim += (f32::from(u8::from(aims)) - self.aim) * ease(9.);
        if self.aim < 0.01 { self.aim = 0. }
        let (up, distance) = (up + 0.7 * self.aim, distance - CLOSER * self.size * self.aim);
        let target = at.position + Vec3::Z * up;
        // Sideways exactly with him, up and down softly; a jump to another place is followed at once.
        if self.focus.distance(target) > 25. { self.focus = target }
        self.focus = target.with_z(self.focus.z + (target.z - self.focus.z) * ease(9.));
        self.distance += (distance + (speed * 0.05).min(2.5) - self.distance) * ease(3.);
        let wish = self.free;
        self.free = 1.;
        self.look();
        self.side = SHOULDER * self.size * self.aim;
        if self.side > 0. {
            let right = Vec3::new(self.yaw.cos(), self.yaw.sin(), 0.);
            if let Some(p) = n.blocked(self.focus, self.focus + right * (self.side + 0.5), ped) { self.side = (p * (self.side + 0.5) - 0.5).max(0.) }
            self.look();
        }
        let from = self.focus + Vec3::new(self.yaw.cos(), self.yaw.sin(), 0.) * self.side;
        // Half a metre further than the camera, so that it never touches the wall.
        let reach = self.distance + 0.5;
        let open = n.blocked(from, from - self.view.forward * reach, ped).map_or(1., |p| ((p * reach - 0.5) / self.distance).clamp(0.08, 1.));
        // In at once, out softly. At speed a lamp post is gone before it matters: only what stays in the way counts, and not with a jerk.
        self.hidden = if open < wish - 0.01 { self.hidden + dt } else { 0. };
        self.free = if open >= wish { wish + (open - wish) * ease(4.) } else if speed < 8. { open } else if self.hidden > 0.12 { wish + (open - wish) * ease(14.) } else { wish };
        self.look();
        self.show(n);
    }
    /// Over to GTA's own camera, softly, looking the same way.
    pub fn lend(&self, n: &Natives, heading: f32) {
        n.call(h::RENDER_SCRIPT_CAMS, &[0, 1, i((LENT * 1e3) as i32), 1, 0, 0]);
        n.call(h::SET_GAMEPLAY_CAM_RELATIVE_HEADING, &[f(wrap(self.yaw - heading.to_radians()).to_degrees())]);
        n.call(h::SET_GAMEPLAY_CAM_RELATIVE_PITCH, &[f(self.pitch.to_degrees()), f(1.)]);
    }
    /// And back again.
    pub fn take_back(&mut self, n: &Natives, at: &Frame) {
        let look = n.vector(h::GET_GAMEPLAY_CAM_ROT, &[2]);
        if look.is_finite() { (self.pitch, self.yaw) = (look.x.to_radians().clamp(-1.2, 0.9), wrap(look.z.to_radians())) }
        let (up, distance) = self.seen[1];
        (self.focus, self.distance, self.free, self.still, self.aim, self.side) = (at.position + Vec3::Z * up, distance, 1., 0., 0., 0.);
        self.look();
        self.show(n);
        n.call(h::RENDER_SCRIPT_CAMS, &[1, 1, i((LENT * 1e3) as i32), 1, 0, 0]);
    }
    fn show(&self, n: &Natives) {
        if self.id == 0 { return }
        let (e, d) = (self.view.eye, f32::to_degrees);
        n.call(h::SET_CAM_COORD, &[i(self.id), f(e.x), f(e.y), f(e.z)]);
        n.call(h::SET_CAM_ROT, &[i(self.id), f(d(self.pitch)), f(0.), f(d(self.yaw)), 2]);
    }
    pub fn start(&mut self, n: &Natives) {
        self.id = n.camera();
        n.call(h::SET_CAM_FOV, &[i(self.id), f(FOV)]);
        self.show(n);
        n.call(h::SET_CAM_ACTIVE, &[i(self.id), 1]);
        n.call(h::RENDER_SCRIPT_CAMS, &[1, 0, 0, 1, 0, 0]);
    }
}
fn vertical() -> f32 { FOV.to_radians() }
fn wrap(a: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    (a + PI).rem_euclid(TAU) - PI
}
#[cfg(test)]
mod tests {
    use super::*;
    fn world(wall: Option<f32>) -> Natives {
        Natives::played_by(move |hash, args| {
            if hash == h::GET_SHAPE_TEST_RESULT {
                if let Some(x) = wall {
                    unsafe { (args[1] as *mut i32).write(1); let mut v = crate::natives::Vector::default(); v.y = x; v.z = 4.6; (args[2] as *mut crate::natives::Vector).write(v) }
                }
                return [2, 0, 0];
            }
            [1, 0, 0]
        })
    }
    #[test]
    fn it_stands_behind_him_turns_and_stays_out_of_walls() {
        let at = Frame { position: Vec3::ZERO, ..Default::default() };
        let mut c = Camera::new(0., &at, &Body::default());
        c.pitch = 0.;
        c.update(&world(None), 0.016, [0., 0.], &at, 1, false, None);
        assert!(c.view.eye.y < -8. && c.view.forward.y > 0.99);
        // A wall 3 m behind him.
        c.update(&world(Some(-3.)), 0.016, [0., 0.], &at, 1, false, None);
        assert!((-3.0..-2.0).contains(&c.view.eye.y), "{}", c.view.eye);
        // Turning right looks east.
        for _ in 0..200 { c.update(&world(None), 0.016, [0., 0.], &at, 1, false, None) }
        c.update(&world(None), 0.016, [std::f32::consts::FRAC_PI_2, 0.], &at, 1, false, None);
        assert!(c.view.forward.x > 0.99, "{}", c.view.forward);
    }
    #[test]
    fn it_comes_round_behind_a_driving_car() {
        let at = Frame { form: Form::Vehicle, heading: 90., velocity: Vec3::new(-20., 0., 0.), ..Default::default() };
        let mut c = Camera::new(0., &at, &Body::default());
        for _ in 0..300 { c.update(&world(None), 0.016, [0., 0.], &at, 1, false, None) }
        assert!(c.view.forward.x < -0.95, "{}", c.view.forward);
    }
    #[test]
    fn it_keeps_the_one_he_is_locked_on_in_view() {
        let at = Frame::default();
        let mut c = Camera::new(0., &at, &Body::default());
        for _ in 0..200 { c.update(&world(None), 0.016, [0., 0.], &at, 1, false, Some(Vec3::new(30., 0., 1.))) }
        assert!(c.view.forward.angle_between(Vec3::new(30., 0., 1.) - c.view.eye) < 0.15, "{}", c.view.forward);
    }
    #[test]
    fn aiming_he_does_not_stand_in_his_own_way() {
        let at = Frame::default();
        let mut c = Camera::new(0., &at, &Body::default());
        c.id = 1;
        for _ in 0..200 { c.update(&world(None), 0.016, [0., 0.], &at, 1, true, None) }
        // How far the line of sight passes him.
        let by = |c: &Camera| (Vec3::Z * 3. - c.view.eye).cross(c.view.forward).x.hypot((Vec3::Z * 3. - c.view.eye).cross(c.view.forward).z);
        assert!(by(&c) > 2., "{}", by(&c));
        for _ in 0..200 { c.update(&world(None), 0.016, [0., 0.], &at, 1, false, None) }
        assert!(c.view.eye.x.abs() < 0.05);
    }
}
