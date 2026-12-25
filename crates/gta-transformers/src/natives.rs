//! GTA's script functions, by name, through ScriptHookV. Only the script's own thread may call them.
//! Taken over in part from the author's own gta-skate-bridge.
use glam::{Quat, Vec3};
use std::ffi::CString;
use std::marker::PhantomData;
use std::rc::Rc;
use std::thread::{self, ThreadId};

pub mod hash {
    #![allow(dead_code)]
    include!(concat!(env!("OUT_DIR"), "/natives.rs"));
}
use hash as h;

#[cfg(feature = "asi")]
unsafe extern "C" {
    pub fn shv_register(module: *mut std::ffi::c_void);
    pub fn shv_unregister(module: *mut std::ffi::c_void);
    pub fn shv_wait();
    pub fn shv_pin() -> i32;
    fn shv_all(what: i32, out: *mut i32, size: i32) -> i32;
    fn shv_call(hash: u64, args: *const u64, count: u32) -> *const u64;
    fn shv_global(index: i32) -> *mut u64;
}
/// The game's vector: every number has a slot of eight bytes.
#[repr(C)]
#[derive(Default, Clone, Copy)]
pub struct Vector { pub x: f32, px: u32, pub y: f32, py: u32, pub z: f32, pz: u32 }
const _: () = assert!(size_of::<Vector>() == 24);
impl Vector {
    pub fn vec(self) -> Vec3 { Vec3::new(self.x, self.y, self.z) }
}
pub fn f(v: f32) -> u64 { u64::from(v.to_bits()) }
pub fn i(v: i32) -> u64 { u64::from(v as u32) }
pub fn b(v: bool) -> u64 { u64::from(v) }
fn ptr<T>(v: &mut T) -> u64 { v as *mut T as u64 }
/// GTA's name hash (Jenkins one-at-a-time, lower case).
pub fn joaat(name: &str) -> u64 {
    let mut n = 0u32;
    for c in name.bytes() {
        n = n.wrapping_add(u32::from(c.to_ascii_lowercase()));
        n = n.wrapping_add(n << 10);
        n ^= n >> 6;
    }
    n = n.wrapping_add(n << 3);
    n ^= n >> 11;
    u64::from(n.wrapping_add(n << 15))
}

/// Asked of ScriptHookV itself. The number is what a played GTA hears.
#[derive(Clone, Copy, PartialEq)]
pub enum World { People = 1, Cars = 2, Things = 3 }
/// What a played GTA hears when one of its scripts' numbers is read or written.
#[cfg(not(feature = "asi"))]
pub const READ: u64 = 4;
#[cfg(not(feature = "asi"))]
pub const WRITE: u64 = 5;
pub struct Natives {
    thread: ThreadId,
    _local: PhantomData<Rc<()>>,
    #[cfg(not(feature = "asi"))]
    #[allow(clippy::type_complexity)]
    play: Rc<dyn Fn(u64, &[u64]) -> [u64; 3]>,
}
impl Natives {
    #[cfg(feature = "asi")]
    pub fn new() -> Self {
        Self { thread: thread::current().id(), _local: PhantomData }
    }
    #[cfg(not(feature = "asi"))]
    #[allow(dead_code)]
    pub fn played_by(play: impl Fn(u64, &[u64]) -> [u64; 3] + 'static) -> Self {
        Self { thread: thread::current().id(), _local: PhantomData, play: Rc::new(play) }
    }
    fn raw(&self, hash: u64, args: &[u64]) -> [u64; 3] {
        assert_eq!(self.thread, thread::current().id(), "a script function called from another thread");
        assert_eq!(h::arity(hash), Some(args.len()), "argument count of script function {hash:#x}");
        #[cfg(not(feature = "asi"))]
        return (self.play)(hash, args);
        #[cfg(feature = "asi")]
        unsafe {
            let out = shv_call(hash, args.as_ptr(), args.len() as u32);
            assert!(!out.is_null(), "script function {hash:#x} is missing in this game");
            // Only a vector is longer than one slot.
            if [h::GET_ENTITY_COORDS, h::GET_GAMEPLAY_CAM_ROT, h::GET_ENTITY_VELOCITY].contains(&hash) { out.cast::<[u64; 3]>().read_unaligned() } else { [out.read_unaligned(), 0, 0] }
        }
    }
    pub fn call(&self, hash: u64, args: &[u64]) -> i32 { self.raw(hash, args)[0] as u32 as i32 }
    pub fn is(&self, hash: u64, args: &[u64]) -> bool { self.call(hash, args) != 0 }
    pub fn float(&self, hash: u64, args: &[u64]) -> f32 { f32::from_bits(self.raw(hash, args)[0] as u32) }
    pub fn vector(&self, hash: u64, args: &[u64]) -> Vec3 { Vec3::from(self.raw(hash, args).map(|v| f32::from_bits(v as u32))) }

    /// Everyone, every vehicle or every object in GTA's world now.
    pub fn all(&self, what: World) -> Vec<i32> {
        assert_eq!(self.thread, thread::current().id(), "a script function called from another thread");
        let mut list = vec![0i32; 2048];
        #[cfg(not(feature = "asi"))]
        let count = (self.play)(what as u64, &[list.as_mut_ptr() as u64])[0] as usize;
        #[cfg(feature = "asi")]
        let count = unsafe { shv_all(what as i32, list.as_mut_ptr(), list.len() as i32) }.max(0) as usize;
        list.truncate(count);
        list
    }
    /// One of the numbers GTA's own scripts share. 0 when there is none. A number fills the lower half of its slot; in the upper half is whatever was
    /// there before **[measured in the game]**.
    pub fn global(&self, index: i32) -> i32 { self.slot(index) as u32 as i32 }
    pub fn set_global(&self, index: i32, value: i32) { self.set_slot(index, self.slot(index) >> 32 << 32 | i(value)) }
    /// The whole slot, for texts.
    pub fn slot(&self, index: i32) -> u64 {
        assert_eq!(self.thread, thread::current().id(), "a script's number asked for from another thread");
        #[cfg(not(feature = "asi"))]
        return (self.play)(READ, &[index as u64])[0];
        #[cfg(feature = "asi")]
        unsafe { let at = shv_global(index); if at.is_null() { 0 } else { at.read() } }
    }
    pub fn set_slot(&self, index: i32, value: u64) {
        assert_eq!(self.thread, thread::current().id(), "a script's number set from another thread");
        #[cfg(not(feature = "asi"))]
        (self.play)(WRITE, &[index as u64, value]);
        #[cfg(feature = "asi")]
        unsafe { let at = shv_global(index); if !at.is_null() { at.write(value) } }
    }
    /// A model's two far corners.
    pub fn size(&self, model: u64) -> [Vec3; 2] {
        let (mut low, mut high) = (Vector::default(), Vector::default());
        self.call(h::GET_MODEL_DIMENSIONS, &[model, ptr(&mut low), ptr(&mut high)]);
        [low.vec(), high.vec()]
    }
    /// The first thing on the line, the map or anything that stands, walks or drives: where, and what (0 for the map).
    pub fn seen(&self, a: Vec3, b: Vec3, except: i32) -> Option<(Vec3, i32)> { self.met(a, b, except).map(|(p, _, e)| (p, e)) }
    /// The same, with the direction its surface faces.
    pub fn met(&self, a: Vec3, b: Vec3, except: i32) -> Option<(Vec3, Vec3, i32)> {
        // 1 map, 2 vehicles, 4 people, 8 people who fall, 16 objects.
        let test = self.call(h::START_EXPENSIVE_SYNCHRONOUS_SHAPE_TEST_LOS_PROBE, &[f(a.x), f(a.y), f(a.z), f(b.x), f(b.y), f(b.z), 31, i(except), 4]);
        let (mut hit, mut at, mut normal, mut entity) = (0i32, Vector::default(), Vector::default(), 0i32);
        let ready = self.call(h::GET_SHAPE_TEST_RESULT, &[i(test), ptr(&mut hit), ptr(&mut at), ptr(&mut normal), ptr(&mut entity)]);
        // The map has a number too, but is no entity.
        (ready == 2 && hit & 0xff != 0 && at.vec().is_finite()).then(|| (at.vec(), normal.vec(), if self.exists(entity) { entity } else { 0 }))
    }
    pub fn exists(&self, entity: i32) -> bool { entity != 0 && self.is(h::DOES_ENTITY_EXIST, &[i(entity)]) }
    /// A little further, as every frame. As a leap (the last argument) GTA would clear people and cars away from the new place
    /// **[without it nobody vanished in the game]**.
    pub fn place(&self, entity: i32, p: Vec3) {
        self.call(h::SET_ENTITY_COORDS_NO_OFFSET, &[i(entity), f(p.x), f(p.y), f(p.z), 1, 1, 0]);
    }
    /// Once, to somewhere else: nothing between is touched.
    pub fn leap(&self, entity: i32, p: Vec3) {
        self.call(h::SET_ENTITY_COORDS_NO_OFFSET, &[i(entity), f(p.x), f(p.y), f(p.z), 1, 1, 1]);
    }
    pub fn turn(&self, entity: i32, q: Quat) {
        self.call(h::SET_ENTITY_QUATERNION, &[i(entity), f(q.x), f(q.y), f(q.z), f(q.w)]);
    }
    pub fn rotation(&self, entity: i32) -> Quat {
        let mut q = [0f32; 4];
        let [x, y, z, w] = &mut q;
        self.call(h::GET_ENTITY_QUATERNION, &[i(entity), ptr(x), ptr(y), ptr(z), ptr(w)]);
        let q = Quat::from_array(q);
        if q.is_finite() && q.length_squared() > 0.5 { q.normalize() } else { Quat::IDENTITY }
    }
    pub fn visible(&self, entity: i32, on: bool) {
        self.call(h::SET_ENTITY_VISIBLE, &[i(entity), b(on), 0]);
    }
    /// A jolt that changes the speed of a thing, or of a person's hips, by `v` (m/s); the rest of a limp body only follows. With `rip` it also tears
    /// loose what is fixed to the ground. (After ScriptHookVDotNet's notes: 1 is an impulse from within, 3 one from outside; 0 is the part every body has.)
    pub fn jolt(&self, entity: i32, v: Vec3, rip: bool) {
        self.call(h::APPLY_FORCE_TO_ENTITY, &[i(entity), if rip { 3 } else { 1 }, f(v.x), f(v.y), f(v.z), 0, 0, 0, 0, 0, 0, 1, 0, 1]);
    }
    /// Another one of a model GTA has loaded, that can move. 0: not this time.
    pub fn copy(&self, model: u64, p: Vec3) -> i32 {
        self.call(h::REQUEST_MODEL, &[model]);
        if !self.is(h::HAS_MODEL_LOADED, &[model]) { return 0 }
        let o = self.call(h::CREATE_OBJECT_NO_OFFSET, &[model, f(p.x), f(p.y), f(p.z), 0, 0, 1, 0]);
        self.call(h::SET_MODEL_AS_NO_LONGER_NEEDED, &[model]);
        o
    }
    pub fn delete_object(&self, object: i32) {
        let mut o = object;
        self.call(h::DELETE_OBJECT, &[ptr(&mut o)]);
    }
    pub fn delete_vehicle(&self, vehicle: i32) {
        self.call(h::SET_ENTITY_AS_MISSION_ENTITY, &[i(vehicle), 1, 1]);
        let mut v = vehicle;
        self.call(h::DELETE_VEHICLE, &[ptr(&mut v)]);
    }
    /// From now on GTA may remove it when nobody looks.
    pub fn let_go(&self, entity: i32) {
        let mut e = entity;
        self.call(h::SET_ENTITY_AS_NO_LONGER_NEEDED, &[ptr(&mut e)]);
    }
    pub fn camera(&self) -> i32 {
        let name = c"DEFAULT_SCRIPTED_CAMERA";
        self.call(h::CREATE_CAM, &[name.as_ptr() as u64, 0])
    }
    /// The ground GTA itself knows below a point.
    pub fn ground(&self, p: Vec3) -> Option<f32> {
        let mut z = 0f32;
        self.is(h::GET_GROUND_Z_FOR_3D_COORD, &[f(p.x), f(p.y), f(p.z), ptr(&mut z), 0, 0]).then_some(z).filter(|z| z.is_finite())
    }
    /// The surface of water at a place, seen from `p`.
    pub fn water(&self, p: Vec3) -> Option<f32> {
        let mut z = 0f32;
        self.is(h::GET_WATER_HEIGHT, &[f(p.x), f(p.y), f(p.z), ptr(&mut z)]).then_some(z).filter(|z| z.is_finite())
    }
    /// How far along the line from `a` to `b` GTA's map is hit, 0 to 1.
    pub fn blocked(&self, a: Vec3, b: Vec3, except: i32) -> Option<f32> {
        // 1: the map only. 4: also glass and other see-through surfaces count.
        let test = self.call(h::START_EXPENSIVE_SYNCHRONOUS_SHAPE_TEST_LOS_PROBE, &[f(a.x), f(a.y), f(a.z), f(b.x), f(b.y), f(b.z), 1, i(except), 4]);
        let (mut hit, mut at, mut normal, mut entity) = (0i32, Vector::default(), Vector::default(), 0i32);
        let ready = self.call(h::GET_SHAPE_TEST_RESULT, &[i(test), ptr(&mut hit), ptr(&mut at), ptr(&mut normal), ptr(&mut entity)]);
        let part = at.vec().distance(a) / a.distance(b).max(1e-3);
        (ready == 2 && hit & 0xff != 0 && part.is_finite()).then_some(part.min(1.))
    }
    /// Where a place is in the picture, 0 to 1 from the upper left corner; None when it is not in it.
    pub fn on_screen(&self, p: Vec3) -> Option<[f32; 2]> {
        let (mut x, mut y) = (0f32, 0f32);
        self.is(h::GET_SCREEN_COORD_FROM_WORLD_COORD, &[f(p.x), f(p.y), f(p.z), ptr(&mut x), ptr(&mut y)]).then_some([x, y]).filter(|v| v.iter().all(|v| (0. ..=1.).contains(v)))
    }
    /// A message above the map.
    pub fn say(&self, text: &str) {
        let short: String = text.chars().filter(|c| *c != '~').take(98).collect();
        let Ok(text) = CString::new(short) else { return };
        self.call(h::BEGIN_TEXT_COMMAND_THEFEED_POST, &[c"STRING".as_ptr() as u64]);
        self.call(h::ADD_TEXT_COMPONENT_SUBSTRING_PLAYER_NAME, &[text.as_ptr() as u64]);
        self.call(h::END_TEXT_COMMAND_THEFEED_POST_TICKER, &[0, 0]);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_hash_as_the_game_does() {
        assert_eq!(joaat("adder"), 0xB779A091);
        assert_eq!(joaat("PLAYER_ZERO"), 0xD7114C9);
        assert!(h::ALL.len() > 40);
    }
}
