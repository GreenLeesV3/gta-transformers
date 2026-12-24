//! Keyboard, mouse and pad to the original's buttons.
use crate::config::Config;
use crate::natives::{Natives, hash as h};
use tf_host::abi::{Input, button as b};
use tf_host::engine::Form;

/// Which keys are down. In the game: Windows, and only while GTA is in front.
pub trait Keys { fn down(&self, key: u8) -> bool; }
#[cfg(feature = "asi")]
pub struct Windows { front: bool }
#[cfg(feature = "asi")]
#[link(name = "user32")]
unsafe extern "system" {
    fn GetAsyncKeyState(key: i32) -> i16;
    fn GetForegroundWindow() -> *mut std::ffi::c_void;
    fn GetWindowThreadProcessId(window: *mut std::ffi::c_void, process: *mut u32) -> u32;
}
#[cfg(feature = "asi")]
impl Windows {
    pub fn now() -> Self {
        let mut process = 0;
        unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &mut process) };
        Self { front: process == std::process::id() }
    }
}
#[cfg(feature = "asi")]
impl Keys for Windows {
    fn down(&self, key: u8) -> bool { self.front && unsafe { GetAsyncKeyState(i32::from(key)) } < 0 }
}

const SHIFT: u8 = 0x10;
const SPACE: u8 = 0x20;
const LEFT_MOUSE: u8 = 1;
const RIGHT_MOUSE: u8 = 2;
const MIDDLE_MOUSE: u8 = 4;

#[derive(Default)]
pub struct Controls {
    pub input: Input,
    /// Radians this frame: right, up.
    pub turn: [f32; 2],
}
pub fn read(n: &Natives, keys: &dyn Keys, config: &Config, form: Form, dt: f32) -> Controls {
    let driving = form == Form::Vehicle;
    let axis = |control: u64| { let v = n.float(h::GET_DISABLED_CONTROL_NORMAL, &[0, control]); if v.is_finite() { v.clamp(-50., 50.) } else { 0. } };
    let mut out = Controls::default();
    // 1 and 2: GTA's own look controls, for mouse and stick alike.
    let look = [axis(1), axis(2)];
    let mut buttons = 0;
    let mut on = |down: bool, button: u32| if down { buttons |= button };
    if n.is(h::IS_USING_KEYBOARD_AND_MOUSE, &[2]) {
        let k = |c: u8| keys.down(c);
        let both = |minus: u8, plus: u8| f32::from(u8::from(k(plus))) - f32::from(u8::from(k(minus)));
        if driving {
            out.input.left = [both(b'A', b'D'), 0.];
            on(k(b'W'), b::JUMP);
            on(k(b'S'), b::ATTACK);
            on(k(SPACE), b::L2);
            on(k(SHIFT), b::L1);
        } else {
            let v = glam::Vec2::new(both(b'A', b'D'), both(b'S', b'W')).normalize_or_zero();
            out.input.left = v.into();
            on(k(SPACE), b::JUMP);
            on(k(b'E'), b::ATTACK);
            on(k(SHIFT), b::L2);
            on(k(b'Q'), b::GRAB);
            on(k(MIDDLE_MOUSE) || k(b'F'), b::L1);
        }
        on(k(LEFT_MOUSE), b::R2);
        on(k(RIGHT_MOUSE), b::R1);
        on(k(b'T'), b::TRANSFORM);
        // The mouse gives a distance, not a speed. GTA's own sensitivity is in it already.
        out.turn = look.map(|v| v * 0.12 * config.mouse);
    } else {
        // The pad's plain buttons (GTA's FRONTEND controls).
        let k = |control: u64| n.is(h::IS_DISABLED_CONTROL_PRESSED, &[2, control]);
        let stick = |control: u64| n.float(h::GET_DISABLED_CONTROL_NORMAL, &[2, control]).clamp(-1., 1.);
        out.input.left = [stick(195), -stick(196)];
        let (a, bb, x, y, lb, rb, lt, rt) = (k(201), k(202), k(203), k(204), k(205), k(206), k(207), k(208));
        if driving {
            on(rt || a, b::JUMP);
            on(lt, b::ATTACK);
            on(rb, b::L2);
            on(lb, b::L1);
            on(x, b::R2);
        } else {
            on(a, b::JUMP);
            on(x, b::ATTACK);
            on(bb, b::GRAB);
            on(lb, b::L1);
            on(rb, b::R1);
            on(lt, b::L2);
            on(rt, b::R2);
        }
        on(y, b::TRANSFORM);
        out.turn = look.map(|v| v.clamp(-1., 1.) * 2.6 * dt * config.stick);
    }
    out.input.buttons = buttons;
    // GTA counts looking down as positive.
    if !config.invert { out.turn[1] = -out.turn[1] }
    out
}
/// He is GTA's vehicle: GTA has the controls, except for getting out and for shooting out of the window. A plane's own guns and missiles are his.
pub fn lend(n: &Natives, armed: bool) {
    // Getting out, entering; 204 is the pad's button for changing.
    for control in [75, 23] { n.call(h::DISABLE_CONTROL_ACTION, &[0, control, 1]); }
    n.call(h::DISABLE_CONTROL_ACTION, &[2, 204, 1]);
    if armed { return }
    // The driver's weapons and aim.
    for control in [24, 25, 68, 69, 70, 91, 92, 114, 140, 141, 142, 257] { n.call(h::DISABLE_CONTROL_ACTION, &[0, control, 1]); }
    let player = n.call(h::PLAYER_ID, &[]) as u64;
    n.call(h::DISABLE_PLAYER_FIRING, &[player, 1]);
}
/// GTA hears nothing of this while he is a Transformer, except its pause menu and its telephone.
pub fn mute(n: &Natives, phone: bool) {
    for group in 0..=2 { n.call(h::DISABLE_ALL_CONTROL_ACTIONS, &[group]); }
    for control in [199, 200] { n.call(h::ENABLE_CONTROL_ACTION, &[0, control, 1]); }
    // 27 takes it out, 172 to 181 are its arrows, buttons and wheel.
    for group in [0, 2] { for control in std::iter::once(27).chain((172..=181).filter(|_| phone)) { n.call(h::ENABLE_CONTROL_ACTION, &[group, control, 1]); } }
    let player = n.call(h::PLAYER_ID, &[]) as u64;
    n.call(h::DISABLE_PLAYER_FIRING, &[player, 1]);
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::natives::f;
    struct Held(&'static [u8]);
    impl Keys for Held { fn down(&self, key: u8) -> bool { self.0.contains(&key) } }
    #[test]
    fn keys_mean_different_things_on_foot_and_on_wheels() {
        let n = Natives::played_by(|hash, args| match hash {
            h::IS_USING_KEYBOARD_AND_MOUSE => [1, 0, 0],
            h::GET_DISABLED_CONTROL_NORMAL if args[1] == 2 => [f(1.), 0, 0],
            _ => [0; 3],
        });
        let c = read(&n, &Held(b"WD "), &Config::default(), Form::Robot, 0.02);
        assert_eq!(c.input.buttons, b::JUMP);
        assert!(c.input.left[0] > 0.7 && c.input.left[1] > 0.7 && c.turn[1] < 0.);
        let c = read(&n, &Held(b"WDT"), &Config::default(), Form::Vehicle, 0.02);
        assert_eq!((c.input.buttons, c.input.left), (b::JUMP | b::TRANSFORM, [1., 0.]));
    }
    #[test]
    fn a_pad_is_read_through_gta() {
        let n = Natives::played_by(|hash, args| match (hash, args.get(1)) {
            (h::GET_DISABLED_CONTROL_NORMAL, Some(196)) => [f(-1.), 0, 0],
            (h::IS_DISABLED_CONTROL_PRESSED, Some(208)) => [1, 0, 0],
            _ => [0; 3],
        });
        let c = read(&n, &Held(b"W"), &Config::default(), Form::Vehicle, 0.02);
        assert_eq!((c.input.buttons, c.input.left[0]), (b::JUMP, 0.));
        let c = read(&n, &Held(b""), &Config::default(), Form::Robot, 0.02);
        assert_eq!((c.input.buttons, c.input.left[1]), (b::R2, 1.));
    }
}
