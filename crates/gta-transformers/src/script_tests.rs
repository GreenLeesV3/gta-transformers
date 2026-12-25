//! The script against a small GTA and a played engine. What matters most: the player always comes back whole.
use crate::config::Config;
use crate::controls::Keys;
use crate::natives::{Natives, READ, Vector, WRITE, f, hash as h, joaat};
use crate::script::{Link, Model, Part, Pictures, Script};
use glam::{Quat, Vec3};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashSet, HashMap};
use std::rc::Rc;
use std::sync::mpsc::{Receiver, Sender, channel, sync_channel};
use tf_host::engine::{Carried, Event, Form, Frame, Job};
use tf_host::effects::Sheet;
use tf_host::fight::{Around, Blast, Blow, Hold, Load};
use tf_host::parts::Pose;

/// Holds T down when true.
struct Change(bool);
impl Keys for Change { fn down(&self, key: u8) -> bool { self.0 && key == b'T' } }
struct Held(&'static [u8]);
impl Keys for Held { fn down(&self, key: u8) -> bool { self.0.contains(&key) } }
struct NoKeys;
impl Keys for NoKeys { fn down(&self, _: u8) -> bool { false } }

#[derive(Clone, Debug)]
struct Thing { at: Vec3, visible: bool, solid: bool, frozen: bool, hurt: bool, ragdoll: bool, speed: Vec3, car: bool, health: i32 }
const PED: i32 = 7;
struct Gta {
    ped: i32,
    things: BTreeMap<i32, Thing>,
    next: i32,
    yes: HashSet<u64>,
    /// The police are arresting him: so often it has to be shaken off.
    cuffs: u32,
    /// What GTA answers when it is asked for a number; and the models that are not the usual ones.
    numbers: HashMap<u64, i32>,
    models: HashMap<i32, u64>,
    /// The player's own voice: his screams are off, how often he was cut short, and whether he is made of air.
    no_pain: bool,
    hushed: u32,
    clear: bool,
    /// Whether they were told not to, since the last frame.
    prevented: bool,
    invalid: bool,
    scripted_camera: bool,
    cameras: i32,
    said: Vec<String>,
    water: Option<f32>,
    panic_on: Option<u64>,
    /// Stands still because it was told to: the player could not walk.
    told: bool,
    /// The vehicle the player sits in.
    seat: Option<i32>,
    /// A ceiling this low over everything.
    ceiling: bool,
    given_away: usize,
    gear: Vec<u64>,
    /// The numbers GTA's scripts share, what the phone's picture was told, which of the phone's buttons are pressed now, and the lit line.
    shared: HashMap<i32, u64>,
    movie: Vec<(String, Vec<String>)>,
    press: Vec<u64>,
    lit: i32,
    blades: usize,
    /// The player's most health, bullets fired in GTA (weapon, owner, from, to), crimes told.
    most: i32,
    bullets: Vec<(u64, i32, Vec3, Vec3)>,
    explosions: Vec<(i32, Vec3)>,
    sheets: usize,
    crimes: usize,
    /// GTA refuses to make vehicles.
    no_cars: bool,
    /// Objects of GTA's own (numbers from 80), those it does not move, how hard a jolt changes that (0: none does), whether a new piece breaks off
    /// then, and who is held as a mission's.
    fixed: BTreeMap<i32, (f32, bool)>,
    /// What a new object of the posts' model is like.
    copies: Option<(f32, bool)>,
    /// GTA moves things and people by itself.
    moves: bool,
    probe: [Vec3; 2],
    kept: HashSet<i32>,
    posts: HashSet<i32>,
}
fn person(at: Vec3) -> Thing { Thing { at, visible: true, solid: true, frozen: false, hurt: true, ragdoll: true, speed: Vec3::ZERO, car: false, health: 200 } }
fn gta() -> (Rc<RefCell<Gta>>, Natives) {
    let g = Rc::new(RefCell::new(Gta {
        ped: PED,
        things: [(PED, person(Vec3::new(10., 20., 31.)))].into(),
        next: 100,
        yes: [h::IS_SCREEN_FADED_IN, h::IS_PLAYER_CONTROL_ON, h::IS_USING_KEYBOARD_AND_MOUSE].into(),
        cuffs: 0,
        numbers: [(h::GET_PLAYER_RADIO_STATION_INDEX, 255), (h::GET_TIME_SINCE_PLAYER_HIT_PED, -1), (h::GET_TIME_SINCE_PLAYER_HIT_VEHICLE, -1)].into(),
        models: HashMap::new(),
        no_pain: false,
        hushed: 0,
        clear: false,
        prevented: false,
        invalid: false,
        scripted_camera: false,
        cameras: 0,
        said: vec![],
        water: None,
        panic_on: None,
        told: false,
        seat: None,
        ceiling: false,
        given_away: 0,
        gear: vec![],
        shared: HashMap::new(),
        movie: vec![],
        press: vec![],
        lit: 0,
        blades: 0,
        no_cars: false,
        fixed: BTreeMap::new(),
        copies: None,
        moves: false,
        probe: [Vec3::ZERO; 2],
        kept: HashSet::new(),
        posts: HashSet::new(),
        most: 200,
        bullets: vec![],
        explosions: vec![],
        sheets: 0,
        crimes: 0,
    }));
    let w = g.clone();
    let n = Natives::played_by(move |hash, a| {
        let mut g = w.borrow_mut();
        if g.panic_on == Some(hash) { g.panic_on = None; drop(g); panic!("as the test wants") }
        let v = |k: usize| f32::from_bits(a[k] as u32);
        let e = a.first().map_or(0, |a| *a as i32);
        let one = |x: bool| [u64::from(x), 0, 0];
        let needs_thing = [h::SET_ENTITY_COORDS_NO_OFFSET, h::SET_ENTITY_VISIBLE, h::SET_ENTITY_COLLISION, h::FREEZE_ENTITY_POSITION, h::SET_ENTITY_QUATERNION, h::SET_VEHICLE_ENGINE_ON, h::SET_VEHICLE_FIXED, h::GET_ENTITY_VELOCITY, h::GET_ENTITY_QUATERNION];
        assert!(!needs_thing.contains(&hash) || g.things.contains_key(&e), "{hash:#x} on a thing that is gone: {e}");
        match hash {
            h::PLAYER_PED_ID => [g.ped as u64, 0, 0],
            h::DOES_ENTITY_EXIST => one(g.things.contains_key(&e)),
            h::IS_MODEL_VALID => one(!g.invalid),
            h::HAS_MODEL_LOADED => one(true),
            h::GET_ENTITY_COORDS => { let p = g.things[&e].at; [f(p.x), f(p.y), f(p.z)] }
            h::GET_ENTITY_CAN_BE_DAMAGED => one(g.things[&e].hurt),
            h::CREATE_OBJECT_NO_OFFSET => {
                g.next += 1;
                let id = g.next;
                g.things.insert(id, person(Vec3::new(v(1), v(2), v(3))));
                if a[0] == 77 { g.posts.insert(id); if let Some(c) = g.copies { g.fixed.insert(id, c); } }
                [id as u64, 0, 0]
            }
            h::APPLY_FORCE_TO_ENTITY => {
                assert!(a[8] == 0 && a[11] == 1 && (a[1] == 3) == (e >= 80));
                let j = Vec3::new(v(2), v(3), v(4));
                match g.fixed.get(&e).copied() {
                    Some((needs, off)) if a[1] == 3 && needs > 0. && j.length() >= needs => {
                        let whole = g.things[&e].clone();
                        let id = if off { g.next += 1; g.next } else { g.fixed.remove(&e); e };
                        g.things.insert(id, Thing { speed: j, solid: true, frozen: false, ..whole });
                        g.posts.insert(id);
                    }
                    Some(_) => {}
                    None => g.things.get_mut(&e).unwrap().speed += j,
                }
                [0; 3]
            }
            h::DELETE_OBJECT => { let id = unsafe { *(a[0] as *const i32) }; assert!(g.things.remove(&id).is_some()); g.kept.remove(&id); [0; 3] }
            h::SET_ENTITY_COORDS_NO_OFFSET => {
                let at = Vec3::new(v(1), v(2), v(3));
                g.things.get_mut(&e).unwrap().at = at;
                // A leap clears the place.
                if a[6] != 0 { g.things.retain(|k, t| *k == e || *k == PED || *k > 100 || t.at.distance(at) > 4.) }
                [0; 3]
            }
            h::SET_ENTITY_VISIBLE => { g.things.get_mut(&e).unwrap().visible = a[1] != 0; [0; 3] }
            h::SET_ENTITY_COLLISION => { g.things.get_mut(&e).unwrap().solid = a[1] != 0; [0; 3] }
            h::FREEZE_ENTITY_POSITION => { g.things.get_mut(&e).unwrap().frozen = a[1] != 0; [0; 3] }
            h::SET_ENTITY_CAN_BE_DAMAGED => { g.things.get_mut(&e).unwrap().hurt = a[1] != 0; [0; 3] }
            h::SET_PED_CAN_RAGDOLL => { g.things.get_mut(&e).unwrap().ragdoll = a[1] != 0; [0; 3] }
            h::TASK_STAND_STILL => { g.told = true; [0; 3] }
            h::CLEAR_PED_TASKS_IMMEDIATELY => { g.told = false; g.seat = None; [0; 3] }
            h::CREATE_VEHICLE => {
                if g.no_cars { return [0; 3] }
                g.next += 1;
                let id = g.next;
                g.things.insert(id, Thing { car: true, ..person(Vec3::new(v(1), v(2), v(3))) });
                [id as u64, 0, 0]
            }
            h::DELETE_VEHICLE => { let id = unsafe { *(a[0] as *const i32) }; assert!(g.seat != Some(id), "deleted with the player in it"); assert!(g.things.remove(&id).is_some_and(|t| t.car)); [0; 3] }
            h::SET_ENTITY_AS_NO_LONGER_NEEDED => { let id = unsafe { *(a[0] as *const i32) }; g.given_away += 1; g.kept.remove(&id); if id > 100 { g.things.remove(&id); } [0; 3] }
            h::SET_PED_INTO_VEHICLE => { g.seat = Some(a[1] as i32); [0; 3] }
            h::IS_PED_IN_VEHICLE => one(g.seat == Some(a[1] as i32)),
            h::SET_ENTITY_VELOCITY => { if g.fixed.contains_key(&e) { return [0; 3] } g.things.get_mut(&e).unwrap().speed = Vec3::new(v(1), v(2), v(3)); [0; 3] }
            // As in GTA: along its nose, whatever it did before.
            h::SET_VEHICLE_FORWARD_SPEED => { g.things.get_mut(&e).unwrap().speed = Vec3::Y * v(1); [0; 3] }
            h::CONTROL_LANDING_GEAR => { g.gear.push(a[1]); [0; 3] }
            h::SET_HELI_BLADES_FULL_SPEED => { g.blades += 1; [0; 3] }
            h::GET_ENTITY_VELOCITY => { let p = g.things[&e].speed; [f(p.x), f(p.y), f(p.z)] }
            h::GET_ENTITY_QUATERNION => { for (k, q) in [0., 0., 0., 1.].into_iter().enumerate() { unsafe { (a[k + 1] as *mut f32).write(q) } } [0; 3] }
            1 | 2 => {
                // The world's people, or its vehicles.
                let list: Vec<i32> = g.things.iter().filter(|(k, t)| (**k < 80 || t.car) && t.car == (hash == 2)).map(|(k, _)| *k).collect();
                for (k, id) in list.iter().enumerate() { unsafe { (a[0] as *mut i32).add(k).write(*id) } }
                [list.len() as u64, 0, 0]
            }
            3 => {
                let list: Vec<i32> = g.things.iter().filter(|(k, t)| **k >= 80 && !t.car).map(|(k, _)| *k).collect();
                for (k, id) in list.iter().enumerate() { unsafe { (a[0] as *mut i32).add(k).write(*id) } }
                [list.len() as u64, 0, 0]
            }
            h::IS_ENTITY_VISIBLE => one(g.things[&e].visible),
            h::DOES_ENTITY_HAVE_PHYSICS => one(true),
            h::GET_ENTITY_MODEL if g.models.contains_key(&e) => [g.models[&e], 0, 0],
            h::IS_PED_HUMAN => one(!g.models.contains_key(&e)),
            h::SET_ENTITY_ALPHA => { assert!(e == PED && a[1] == 0); g.clear = true; [0; 3] }
            h::RESET_ENTITY_ALPHA => { g.clear = false; [0; 3] }
            h::DISABLE_PED_PAIN_AUDIO => { g.no_pain = a[1] != 0; [0; 3] }
            h::STOP_CURRENT_PLAYING_AMBIENT_SPEECH => { g.yes.remove(&h::IS_AMBIENT_SPEECH_PLAYING); g.hushed += 1; [0; 3] }
            h::GET_ENTITY_MODEL => [if g.posts.contains(&e) { 77 } else { 5 }, 0, 0],
            h::SET_ENTITY_AS_MISSION_ENTITY => { g.kept.insert(e); [0; 3] }
            h::IS_ENTITY_A_MISSION_ENTITY => one(g.kept.contains(&e)),
            h::IS_ENTITY_DEAD => one(g.yes.contains(&hash) || g.things.get(&e).is_some_and(|t| t.health < 100)),
            h::IS_ENTITY_A_PED => one(e < 80 && g.things.get(&e).is_some_and(|t| !t.car)),
            h::IS_ENTITY_A_VEHICLE => one(g.things.get(&e).is_some_and(|t| t.car)),
            h::GET_ENTITY_HEALTH => [g.things[&e].health as u64, 0, 0],
            h::SET_ENTITY_HEALTH => { let most = if e == PED { g.most } else { 200 }; g.things.get_mut(&e).unwrap().health = (a[1] as i32).min(most); [0; 3] }
            h::GET_PED_MAX_HEALTH => [g.most as u64, 0, 0],
            h::SET_PED_MAX_HEALTH => { g.most = a[1] as i32; [0; 3] }
            h::GET_VEHICLE_BODY_HEALTH | h::GET_VEHICLE_ENGINE_HEALTH => [f(1000.), 0, 0],
            h::HAS_WEAPON_ASSET_LOADED | h::HAS_STREAMED_TEXTURE_DICT_LOADED => one(true),
            h::GET_MODEL_DIMENSIONS if a[0] == 77 => { for (k, s) in [(1, 0f32), (2, 1.)] { unsafe { let mut p = Vector::default(); (p.x, p.y, p.z) = (0.3 * s, 0.3 * s, 6. * s); (a[k] as *mut Vector).write(p) } } [0; 3] }
            h::GET_MODEL_DIMENSIONS => { for (k, s) in [(1, -1f32), (2, 1.)] { unsafe { let mut p = Vector::default(); (p.x, p.y, p.z) = (s, 2.4 * s, 0.7 * s); (a[k] as *mut Vector).write(p) } } [0; 3] }
            h::ADD_OWNED_EXPLOSION => { assert_eq!((a[6], a[7]), (0, 1), "neither heard nor seen"); g.explosions.push((e, Vec3::new(v(1), v(2), v(3)))); [0; 3] }
            h::DRAW_TEXTURED_POLY => { let t = |k: usize| unsafe { std::ffi::CStr::from_ptr(a[k] as _) }.to_str().unwrap().to_string(); assert_eq!((t(13), t(14)), ("tfx".into(), "one".into())); assert_eq!((a[9], a[12]), (200, 90)); g.sheets += 1; [0; 3] }
            h::SHOOT_SINGLE_BULLET_BETWEEN_COORDS => { g.bullets.push((a[8], a[9] as i32, Vec3::new(v(0), v(1), v(2)), Vec3::new(v(3), v(4), v(5)))); [0; 3] }
            h::REPORT_CRIME => { g.crimes += 1; [0; 3] }
            h::GET_SCRIPT_TASK_STATUS => [if g.told { 1 } else { 7 }, 0, 0],
            h::CREATE_CAM => { g.cameras += 1; [55, 0, 0] }
            h::DESTROY_CAM => { g.cameras -= 1; [0; 3] }
            h::RENDER_SCRIPT_CAMS => { g.scripted_camera = a[0] != 0; [0; 3] }
            h::START_EXPENSIVE_SYNCHRONOUS_SHAPE_TEST_LOS_PROBE => { g.probe = [Vec3::new(v(0), v(1), v(2)), Vec3::new(v(3), v(4), v(5))]; [0; 3] }
            // Where things move, there is flat ground.
            h::GET_SHAPE_TEST_RESULT if g.moves => {
                let [from, to] = g.probe;
                let hit = from.z > 30. && to.z < 30.;
                let at = from.lerp(to, (from.z - 30.) / (from.z - to.z).max(1e-6));
                let set = |k: usize, p: Vec3| unsafe { let mut w = Vector::default(); (w.x, w.y, w.z) = (p.x, p.y, p.z); (a[k] as *mut Vector).write(w) };
                if hit { set(2, at); set(3, Vec3::Z) }
                unsafe { (a[1] as *mut i32).write(i32::from(hit)) }
                [2, 0, 0]
            }
            h::GET_GROUND_Z_FOR_3D_COORD if g.moves => { unsafe { (a[3] as *mut f32).write(30.) } one(true) }
            h::GET_SHAPE_TEST_RESULT => { unsafe { (a[2] as *mut Vector).write(Vector::default()); (a[1] as *mut i32).write(i32::from(g.ceiling)) } [2, 0, 0] }
            h::GET_WATER_HEIGHT => { if let Some(z) = g.water { unsafe { (a[3] as *mut f32).write(z) } } one(g.water.is_some()) }
            h::ADD_TEXT_COMPONENT_SUBSTRING_PLAYER_NAME => { let t = unsafe { std::ffi::CStr::from_ptr(a[0] as _) }.to_str().unwrap().into(); g.said.push(t); [0; 3] }
            READ => [g.shared.get(&(a[0] as i32)).copied().unwrap_or(0), 0, 0],
            WRITE => { g.shared.insert(a[0] as i32, a[1]); [0; 3] }
            h::BEGIN_SCALEFORM_MOVIE_METHOD => { let t = unsafe { std::ffi::CStr::from_ptr(a[1] as _) }.to_str().unwrap().into(); g.movie.push((t, vec![])); one(true) }
            h::SCALEFORM_MOVIE_METHOD_ADD_PARAM_INT => { let v = (a[0] as i32).to_string(); g.movie.last_mut().unwrap().1.push(v); [0; 3] }
            h::END_TEXT_COMMAND_SCALEFORM_STRING => { let t = g.said.pop().unwrap(); g.movie.last_mut().unwrap().1.push(t); [0; 3] }
            h::IS_SCALEFORM_MOVIE_METHOD_RETURN_VALUE_READY | h::HAS_SCALEFORM_MOVIE_LOADED => one(true),
            h::GET_SCALEFORM_MOVIE_METHOD_RETURN_VALUE_INT => [g.lit as u32 as u64, 0, 0],
            h::IS_CONTROL_JUST_PRESSED => one(g.press.contains(&a[1])),
            h::IS_PLAYER_BEING_ARRESTED => one(g.yes.contains(&hash) || a[1] == 1 && g.cuffs > 0),
            h::RESET_PLAYER_ARREST_STATE => { g.cuffs = g.cuffs.saturating_sub(1); [0; 3] }
            h::PREVENT_ARREST_STATE_THIS_FRAME => { g.prevented = true; [0; 3] }
            _ if g.numbers.contains_key(&hash) => [g.numbers[&hash] as u32 as u64, 0, 0],
            _ => one(g.yes.contains(&hash)),
        }
    });
    (g, n)
}
/// The engine, played by the test: it answers what is asked, at once.
struct Played { who: Vec<String>, jobs: Receiver<Job>, events: Sender<Event>, at: Vec3, frames: usize, parts: Vec<(u32, Pose)>, stopped: usize, speed: f32, fall: f32, asleep: u32, changes: usize, told: f64, form: Form, turn: f64, carried: Option<Carried>, others: usize, hurt: Vec<usize>, blows: Vec<Blow>, blasts: Vec<Blast>, sheets: Vec<Sheet>, seen: Around, load: Option<Load>, released: Vec<(i32, bool)> }
fn engine() -> (Played, Link) {
    let (tx, jobs) = sync_channel(32);
    let (events, rx) = channel();
    (Played { who: vec![], jobs, events, at: Vec3::ZERO, frames: 0, parts: vec![], stopped: 0, speed: 0., fall: 0., asleep: 0, changes: 0, told: 0., form: Form::Robot, turn: 0., carried: None, others: 0, hurt: vec![], blows: vec![], blasts: vec![], sheets: vec![], seen: Around::default(), load: None, released: vec![] }, Link::new((tx, rx)))
}
impl Played {
    fn answer(&mut self) {
        if self.asleep > 0 { self.asleep -= 1; return }
        while let Ok(j) = self.jobs.try_recv() {
            let frame = |s: &Self, epoch| Event::Frame(Box::new(Frame { epoch, position: s.at, safe: s.at, parts: s.parts.clone(), ..Default::default() }));
            let _ = match j {
                Job::Become(role) => { self.who.push(role.character); Ok(()) }
                Job::Load => self.events.send(Event::Ready { seconds: 1. }),
                Job::Start { epoch, at, .. } => { self.at = at; self.events.send(frame(self, epoch)) }
                Job::Frame { epoch, time, dt, input, carried, around, .. } => {
                    self.others = around.others.len();
                    self.hurt.extend(around.hurt.iter().map(|h| h.0));
                    self.seen = around;
                    // As the library does: a short stop when he changes, and his other form 0.7 s later.
                    let changes = input.buttons & tf_host::abi::button::TRANSFORM != 0;
                    if changes && self.form != Form::Changing {
                        (self.told, self.turn, self.asleep) = (time, if self.form == Form::Robot { 1. } else { -1. }, 1);
                        self.form = Form::Changing;
                    }
                    if self.form == Form::Changing && time - self.told > 0.7 { self.form = if self.turn > 0. { Form::Vehicle } else { Form::Robot } }
                    self.changes += usize::from(changes);
                    self.carried = carried;
                    if self.form == Form::Vehicle && let Some(c) = carried { self.at = c.ground }
                    self.frames += 1;
                    let drift = Vec3::new(self.speed, 0., self.fall);
                    self.at += drift * dt;
                    let Event::Frame(f) = frame(self, epoch) else { unreachable!() };
                    self.events.send(Event::Frame(Box::new(Frame { time, drift, velocity: drift, form: self.form, health: 1500., full: 1500., blows: std::mem::take(&mut self.blows), blasts: std::mem::take(&mut self.blasts), sheets: self.sheets.clone(), load: self.load, released: std::mem::take(&mut self.released), ..*f }))).unwrap();
                    if self.asleep > 0 { return }
                    Ok(())
                }
                Job::Stop => { self.stopped += 1; Ok(()) }
            };
        }
    }
}
fn pose(x: f32) -> Pose { Pose { position: Vec3::new(x, 0., 0.), rotation: Quat::IDENTITY } }
struct Play<'a> { g: Rc<RefCell<Gta>>, e: Played, s: Script<'a>, now: f64 }
impl<'a> Play<'a> {
    fn new(link: &'a mut Link, e: Played) -> Self {
        let (g, n) = gta();
        let models = vec![Model { name: "tf_a".into(), count: 1 }, Model { name: "tf_b".into(), count: 20 }];
        let s = Script::new(n, Config::default(), models, Pictures::new("tfx", &["one".into()]), link, |t| println!("{t}"));
        Self { g, e, s, now: 0. }
    }
    fn tick(&mut self, toggled: bool) {
        self.now += 0.02;
        {
            let g = &mut *self.g.borrow_mut();
            for (id, t) in &mut g.things {
                // Our own parts are placed, and never let loose.
                if !g.moves || *id < 20 || t.frozen || t.car || g.fixed.contains_key(id) || (*id > 100 && !g.posts.contains(id)) { continue }
                t.speed.z -= 9.8 * 0.02;
                t.at += t.speed * 0.02;
                if t.at.z < 30.3 { (t.at.z, t.speed) = (30.3, Vec3::ZERO) }
            }
        }
        self.s.tick(self.now, &NoKeys, toggled) }
    fn run(&mut self, ticks: usize) { for _ in 0..ticks { self.e.answer(); self.tick(false) } }
    fn begin(&mut self) {
        self.e.parts = vec![(0, pose(1.)), (1, pose(2.)), (1, pose(3.))];
        self.tick(true);
        self.run(8);
        assert!(self.s.active(), "{:?}", self.g.borrow().said);
    }
    /// The player is whole, and nothing of ours is left.
    fn whole(&self) {
        assert!(self.s.off());
        let g = self.g.borrow();
        assert_eq!(g.things.keys().filter(|k| **k > 100).count(), 0, "objects left behind");
        for t in g.things.values() { assert!(t.visible && t.solid && !t.frozen && t.hurt && t.ragdoll, "{t:?}") }
        assert!(!g.scripted_camera && g.cameras == 0 && !g.told && !g.no_pain && !g.clear);
        assert_eq!((g.things[&g.ped.min(PED)].health, g.most), (200, 200), "the player's own health");
    }
}
#[test]
fn the_key_brings_him_and_sends_him_away() {
    let (e, mut link) = engine();
    let mut p = Play::new(&mut link, e);
    p.begin();
    {
        let g = p.g.borrow();
        let ped = &g.things[&PED];
        assert!(!ped.visible && ped.solid && ped.frozen && ped.hurt && !ped.ragdoll && g.scripted_camera);
        let shown: Vec<_> = g.things.iter().filter(|(k, t)| **k > 100 && t.visible).map(|(_, t)| t.at.x).collect();
        assert_eq!(shown, [1., 2., 3.]);
        assert_eq!(g.things.values().filter(|t| t.car && !t.visible).count(), 1);
        assert_eq!(g.things.len(), 23);
    }
    // One part less: it is hidden, not left standing in the air.
    p.e.parts.pop();
    p.run(3);
    assert_eq!(p.g.borrow().things.iter().filter(|(k, t)| **k > 100 && t.visible).count(), 2);
    assert!((p.g.borrow().things[&PED].at.x - p.e.at.x).abs() < 1.5);
    p.tick(true);
    p.whole();
    assert!((p.g.borrow().things[&PED].at.z - 31.).abs() < 0.01);
    // And again.
    p.run(2);
    assert_eq!(p.e.stopped, 2);
    p.begin();
    p.tick(true);
    p.whole();
}
#[test]
fn whatever_goes_wrong_he_comes_back() {
    type Break = fn(&mut Play);
    let breaks: [(&str, Break); 9] = [
        ("the library fails", |p| { p.e.events.send(Event::Failed { epoch: 0, text: "TF_FAULTED".into() }).unwrap(); }),
        ("he dies", |p| { p.g.borrow_mut().yes.insert(h::IS_ENTITY_DEAD); }),
        ("a cutscene", |p| { p.g.borrow_mut().yes.insert(h::IS_CUTSCENE_PLAYING); }),
        ("the screen fades", |p| { p.g.borrow_mut().yes.remove(&h::IS_SCREEN_FADED_IN); }),
        ("a character switch", |p| { p.g.borrow_mut().yes.insert(h::IS_PLAYER_SWITCH_IN_PROGRESS); }),
        ("an online session", |p| { p.g.borrow_mut().yes.insert(h::NETWORK_IS_SESSION_STARTED); }),
        ("a mission takes the controls", |p| { p.g.borrow_mut().yes.remove(&h::IS_PLAYER_CONTROL_ON); }),
        ("an arrest", |p| { p.g.borrow_mut().yes.insert(h::IS_PLAYER_BEING_ARRESTED); }),
        ("another character", |p| { let mut g = p.g.borrow_mut(); g.things.insert(8, person(Vec3::ZERO)); g.ped = 8 }),
    ];
    for (name, broken) in breaks {
        println!("== {name}");
        let (e, mut link) = engine();
        let mut p = Play::new(&mut link, e);
        p.begin();
        broken(&mut p);
        p.run(2);
        assert!(p.s.off());
        // Whatever kept GTA busy is over: now he must be able to walk.
        {
            let mut g = p.g.borrow_mut();
            g.yes.insert(h::IS_SCREEN_FADED_IN);
            for busy in [h::IS_CUTSCENE_PLAYING, h::IS_PLAYER_SWITCH_IN_PROGRESS, h::IS_ENTITY_DEAD] { g.yes.remove(&busy); }
        }
        p.run(2);
        p.whole();
    }
}
#[test]
fn the_police_cannot_arrest_a_robot() {
    let (e, mut link) = engine();
    let mut p = Play::new(&mut link, e);
    p.g.borrow_mut().cuffs = 1;
    p.tick(true);
    assert!(p.s.off() && !p.g.borrow().prevented, "with his hands up he stays a person");
    p.g.borrow_mut().cuffs = 0;
    p.begin();
    for tries in [1, 1, 4] {
        {
            let mut g = p.g.borrow_mut();
            g.cuffs = tries;
            // His hands go up.
            g.told = false;
        }
        for _ in 0..110 {
            p.g.borrow_mut().prevented = false;
            p.tick(false);
            assert!(p.s.active() && p.g.borrow().prevented);
        }
        let g = p.g.borrow();
        assert!(g.cuffs == 0 && g.told && g.things[&PED].frozen && !g.things[&PED].visible);
    }
    // One that cannot be shaken off ends it, and he is not left standing there frozen.
    p.g.borrow_mut().cuffs = 1000;
    p.run(100);
    assert!(p.s.active());
    p.run(80);
    assert!(p.s.off());
    p.g.borrow_mut().cuffs = 0;
    p.g.borrow_mut().prevented = false;
    p.run(2);
    p.whole();
    assert!(!p.g.borrow().prevented, "a person can be arrested as ever");
}
#[test]
fn the_police_at_the_car_do_not_throw_him_out() {
    let (e, mut link) = engine();
    let mut p = Play::driving(&mut link, e);
    let seat = p.g.borrow().seat;
    p.g.borrow_mut().cuffs = 3;
    p.run(110);
    assert!(p.s.active() && p.g.borrow().cuffs == 0 && seat.is_some() && p.g.borrow().seat == seat);
}
#[test]
fn a_library_that_hangs_is_given_up() {
    let (e, mut link) = engine();
    let mut p = Play::new(&mut link, e);
    p.begin();
    for _ in 0..600 { p.tick(false); if p.s.off() { break } }
    p.whole();
    p.tick(true);
    assert!(p.s.off() && p.g.borrow().said.last().unwrap().contains("Restart"));
}
#[test]
fn nothing_happens_to_the_player_while_loading_fails() {
    let (e, mut link) = engine();
    let mut p = Play::new(&mut link, e);
    p.g.borrow_mut().invalid = true;
    p.tick(true);
    p.whole();
    p.g.borrow_mut().invalid = false;
    // The engine never gets ready.
    p.tick(true);
    // Impatience does not stop it; much later the key does.
    p.tick(true);
    assert!(!p.s.off());
    p.now += 5.;
    p.tick(true);
    p.whole();
    p.tick(true);
    for _ in 0..4600 { p.tick(false); let g = p.g.borrow(); assert!(g.things[&PED].visible && !g.things[&PED].frozen); }
    p.whole();
    p.g.borrow_mut().yes.insert(h::IS_PED_IN_ANY_VEHICLE);
    p.tick(true);
    p.whole();
}
#[test]
fn the_pause_menu_stops_him_and_deep_water_is_no_floor() {
    let (e, mut link) = engine();
    let mut p = Play::new(&mut link, e);
    p.begin();
    p.g.borrow_mut().yes.insert(h::IS_PAUSE_MENU_ACTIVE);
    p.run(1);
    let frames = p.e.frames;
    p.run(20);
    assert!(p.e.frames <= frames + 4 && p.s.active());
    p.g.borrow_mut().yes.remove(&h::IS_PAUSE_MENU_ACTIVE);
    p.run(9);
    assert!(p.e.frames > frames + 4);
    p.g.borrow_mut().water = Some(90.);
    p.tick(true);
    p.whole();
    assert_eq!(p.g.borrow().things[&PED].at.z, 90.);
}
#[test]
fn a_fault_in_our_own_code_gives_him_back_too() {
    for hash in [h::SET_CAM_COORD, h::SET_ENTITY_QUATERNION, h::DISABLE_ALL_CONTROL_ACTIONS, h::GET_DISABLED_CONTROL_NORMAL] {
        let (e, mut link) = engine();
        let mut p = Play::new(&mut link, e);
        p.begin();
        p.e.answer();
        p.g.borrow_mut().panic_on = Some(hash);
        assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| p.tick(false))).is_err());
        p.s.leave("fault");
        p.whole();
    }
}
#[test]
fn he_moves_evenly_through_uneven_and_late_frames() {
    let (e, mut link) = engine();
    let mut p = Play::new(&mut link, e);
    p.e.speed = 20.;
    p.begin();
    p.run(60);
    let (mut last, mut worst) = (p.g.borrow().things[&PED].at.x, 0f32);
    for k in 0..200 {
        // Frames of 12 to 28 ms, and every 25th time an answer that takes four frames.
        let dt = [0.012, 0.02, 0.028, 0.016][k % 4];
        if k % 25 > 3 { p.e.answer() }
        p.now += dt;
        p.s.tick(p.now, &NoKeys, false);
        let x = p.g.borrow().things[&PED].at.x;
        worst = worst.max(((x - last) / dt as f32 - 20.).abs());
        last = x;
    }
    assert!(worst < 0.5, "up to {worst} m/s off an even 20");
    p.tick(true);
    p.whole();
}
#[test]
fn a_cutscene_that_is_only_loaded_changes_nothing() {
    let (e, mut link) = engine();
    let mut p = Play::new(&mut link, e);
    p.g.borrow_mut().yes.insert(h::IS_CUTSCENE_ACTIVE);
    p.begin();
    p.run(100);
    assert!(p.s.active());
    p.tick(true);
    p.whole();
}
#[test]
fn a_change_of_form_does_not_stop_him() {
    let (e, mut link) = engine();
    let mut p = Play::new(&mut link, e);
    p.e.speed = 20.;
    p.begin();
    p.run(60);
    let mut last = p.g.borrow().things[&PED].at.x;
    p.s.log("the key goes down at frame 5");
    let pressed = p.now + 0.017 * 6.;
    for k in 0..200 {
        p.e.answer();
        p.now += 0.017;
        p.s.tick(p.now, &Change((5..9).contains(&k)), false);
        let x = p.g.borrow().things[&PED].at.x;
        if p.g.borrow().seat.is_some() { break }
        let speed = (x - last) / 0.017;
        assert!((speed - 20.).abs() < 0.5, "frame {k}: {speed} m/s");
        last = x;
    }
    assert!((3..12).contains(&p.e.changes), "told {} times", p.e.changes);
    // What the player asked for: he begins to change at once, not after a moment of waiting.
    assert!(p.e.told - pressed < 0.08, "told {:.3} s after the key", p.e.told - pressed);
    p.tick(true);
    p.whole();
}
impl Play<'_> {
    fn press(&mut self, ticks: usize) { for k in 0..ticks { self.e.answer(); self.now += 0.02; self.s.tick(self.now, &Change(k < 5), false); self.roll() } }
    /// GTA moves what drives.
    fn roll(&mut self) {
        let mut g = self.g.borrow_mut();
        if let Some(car) = g.seat { let t = g.things.get_mut(&car).unwrap(); assert!(!t.frozen && t.solid); t.at += t.speed * 0.02; let at = t.at; g.things.get_mut(&PED).unwrap().at = at }
    }
    fn parts(&self) -> usize { self.g.borrow().things.iter().filter(|(k, t)| **k > 100 && !t.car && t.visible).count() }
    fn car(&self) -> Option<Thing> { self.g.borrow().things.values().find(|t| t.car).cloned() }
    fn driving(link: &'_ mut Link, e: Played) -> Play<'_> {
        let mut p = Play::new(link, e);
        p.e.speed = 20.;
        p.begin();
        let car = p.car().expect("a car, waiting");
        assert!(!car.visible && !car.solid && car.frozen);
        p.press(60);
        p
    }
}
#[test]
fn as_a_car_he_is_gtas_own_and_comes_back_where_it_drove() {
    let (e, mut link) = engine();
    let mut p = Play::driving(&mut link, e);
    let car = p.car().unwrap();
    assert!(p.g.borrow().seat.is_some() && car.visible && p.parts() == 0 && !p.g.borrow().scripted_camera);
    assert!((car.speed.x - 20.).abs() < 0.1, "he keeps his speed: {}", car.speed);
    // It turns off somewhere the library knows nothing of.
    let id = p.g.borrow().seat.unwrap();
    p.g.borrow_mut().things.get_mut(&id).unwrap().speed = Vec3::new(0., 30., 0.);
    for _ in 0..100 { p.e.answer(); p.tick(false); p.roll() }
    let there = p.car().unwrap().at;
    assert!(p.e.carried.is_some_and(|c| c.ground.distance(there) < 4.) && p.e.at.y > 60., "the library's car follows");
    // Low ceiling: he stays a car.
    p.g.borrow_mut().ceiling = true;
    p.press(30);
    assert!(p.g.borrow().seat.is_some() && p.g.borrow().said.last().unwrap().contains("no room"));
    p.g.borrow_mut().ceiling = false;
    p.run(3);
    // And back: never both, never neither.
    for k in 0..60 {
        p.e.answer();
        p.now += 0.02;
        p.s.tick(p.now, &Change(k < 5), false);
        p.roll();
        assert_eq!(p.car().unwrap().visible, p.parts() == 0, "tick {k}");
    }
    let g = p.g.borrow();
    let ped = &g.things[&PED];
    assert!(g.seat.is_none() && g.scripted_camera && !ped.visible && ped.frozen && g.told);
    assert!(ped.at.y > 60., "he stands where the car was: {}", ped.at);
    drop(g);
    p.press(60);
    assert!(p.g.borrow().seat.is_some(), "the same car serves again");
    p.tick(true);
    p.whole();
}
#[test]
fn a_car_in_the_air_keeps_flying() {
    let (e, mut link) = engine();
    let mut p = Play::new(&mut link, e);
    (p.e.speed, p.e.fall) = (20., 4.);
    p.begin();
    p.press(60);
    let car = p.car().unwrap();
    assert!(p.g.borrow().seat.is_some() && car.speed.abs_diff_eq(Vec3::new(20., 0., 4.), 0.1), "{}", car.speed);
    p.tick(true);
    p.whole();
}
/// BumbleBee and Starscream, as from the pack.
fn both() -> Vec<Part> {
    [("BumbleBee", "tf_b", [0.1, 0.]), ("Starscream", "tf_s", [2.3, 0.7])].into_iter().map(|(name, model, offset)| Part { name: name.into(), models: vec![Model { name: "tf_a".into(), count: 1 }, Model { name: model.into(), count: 20 }], gone: vec![], rotor: vec![], dictionary: "tfx".into(), pictures: vec!["one".into()], offset, voice: None }).collect()
}
#[test]
fn a_plane_is_flown_by_gta_and_the_player_comes_down_to_the_street() {
    let (e, mut link) = engine();
    let mut p = Play::new(&mut link, e);
    p.s.cast(both(), 1);
    (p.e.speed, p.e.fall) = (0., 3.);
    p.begin();
    assert_eq!(p.e.who, ["Starscream"]);
    // Under a bridge he does not take off.
    p.g.borrow_mut().ceiling = true;
    p.press(30);
    assert!(p.g.borrow().seat.is_none() && p.g.borrow().said.last().unwrap().contains("take off"));
    p.g.borrow_mut().ceiling = false;
    p.run(3);
    p.press(60);
    let id = p.g.borrow().seat.expect("he is the plane");
    let plane = p.car().unwrap();
    assert!(plane.visible && plane.speed.y >= 55. && p.parts() == 0, "fast enough to fly: {}", plane.speed);
    // The library's jet follows, by as much as the pack says.
    p.g.borrow_mut().things.get_mut(&id).unwrap().speed = Vec3::ZERO;
    p.run(5);
    let at = p.car().unwrap().at;
    assert!(p.e.carried.is_some_and(|c| (at - c.ground).abs_diff_eq(Vec3::new(0., 2.3, 0.7), 1e-3)), "{:?} {at}", p.e.carried);
    // High up it is shot to pieces: he is the robot again, and gets a new one.
    p.g.borrow_mut().things.get_mut(&id).unwrap().at.z = 500.;
    p.run(3);
    p.g.borrow_mut().things.get_mut(&id).unwrap().health = 0;
    p.run(60);
    assert!(p.parts() > 0 && !p.g.borrow().things.contains_key(&id));
    p.run(60);
    p.press(60);
    assert!(p.g.borrow().seat.is_some_and(|new| new != id));
    // The player ends on the ground.
    p.g.borrow_mut().moves = true;
    p.tick(true);
    p.run(3);
    p.whole();
    assert!((p.g.borrow().things[&PED].at.z - 31.).abs() < 1.1, "{}", p.g.borrow().things[&PED].at);
}
#[test]
fn a_helicopter_hovers_lands_and_lets_him_get_up_from_there() {
    let (e, mut link) = engine();
    let mut p = Play::new(&mut link, e);
    let part = |name: &str| Part { name: name.into(), offset: [1.8, 1.1], ..both().remove(1) };
    p.s.cast(vec![part("Blackout")], 0);
    (p.e.speed, p.e.fall) = (0., 3.);
    p.begin();
    p.g.borrow_mut().numbers.insert(h::GET_ENTITY_HEIGHT_ABOVE_GROUND, 17f32.to_bits() as i32);
    p.press(60);
    let id = p.g.borrow().seat.expect("he is the helicopter");
    assert!(p.car().unwrap().speed.length() < 5., "it may stand still in the air: {}", p.car().unwrap().speed);
    let gear = |p: &Play| p.g.borrow().gear.clone();
    assert_eq!((gear(&p), p.g.borrow().blades), (vec![3], 1));
    // Low: the wheels come out, once. A little higher they stay, up in the air they go in.
    for (up, all) in [(8f32, vec![3, 2]), (12., vec![3, 2]), (15., vec![3, 2, 1]), (12., vec![3, 2, 1])] {
        p.g.borrow_mut().numbers.insert(h::GET_ENTITY_HEIGHT_ABOVE_GROUND, up.to_bits() as i32);
        p.run(5);
        assert_eq!(gear(&p), all, "{up} m up");
    }
    // Landed it is lower than the library's: that one stays above the ground (30 m here).
    p.g.borrow_mut().moves = true;
    { let mut g = p.g.borrow_mut(); let t = g.things.get_mut(&id).unwrap(); (t.at.z, t.speed) = (30.6, Vec3::ZERO); }
    p.run(5);
    assert!(p.e.carried.is_some_and(|c| (c.ground.z - 30.1).abs() < 1e-3), "{:?}", p.e.carried);
    p.tick(true);
    p.run(3);
    p.whole();
}
/// What GTA has in the upper half of a number's slot.
const JUNK: u64 = 593 << 32;
/// GTA's phone, as its scripts of this version leave it in the player's hand: the home screen, drawn, with eight apps.
fn phone(p: &Play) {
    let mut g = p.g.borrow_mut();
    let mut put = |at: i32, t: &str| for (k, c) in t.bytes().chain([0]).collect::<Vec<_>>().chunks(8).enumerate() {
        let mut b = [0u8; 8];
        b[..c.len()].copy_from_slice(c);
        g.shared.insert(at + k as i32, u64::from_le_bytes(b));
    };
    for (id, label, script) in [(0, "CELL_0", "appContacts"), (1, "CELL_1", "appTextMessage")] { put(9510 + id * 15, label); put(9515 + id * 15, script) }
    put(21655, "Phone_SoundSet_Michael");
    for (id, script) in [(0, "appContacts"), (1, "appTextMessage")] { g.shared.insert(9519 + id * 15, JUNK | joaat(script)); }
    g.shared.extend([(9509, 37), (10065, 37), (10103, 37), (10141, 1), (21646, 4), (21647, 3), (21667, 6), (21669, 0), (9502, 1 << 14)].map(|(at, v)| (at, JUNK | v)));
    for k in 0..8 { g.shared.insert(10104 + k, JUNK | 1); }
    g.shared.insert(10112, JUNK);
    g.numbers.insert(h::GET_NUMBER_OF_THREADS_RUNNING_THE_SCRIPT_WITH_THIS_HASH, 1);
}
/// The ninth place is chosen: GTA waits for the app's script.
fn open_app(p: &mut Play) {
    p.run(2);
    { let mut g = p.g.borrow_mut(); let app = g.shared[&(10066 + 8)]; g.shared.insert(21669, app); g.shared.insert(21667, JUNK | 7); *g.shared.get_mut(&9502).unwrap() |= 1 << 23; }
    p.run(15);
}
fn press(p: &mut Play, control: u64) { p.g.borrow_mut().press = vec![control]; p.tick(false); p.g.borrow_mut().press.clear(); p.run(2) }
#[test]
fn he_is_chosen_on_the_phone() {
    let (e, mut link) = engine();
    let mut p = Play::new(&mut link, e);
    p.s.cast(both(), 0);
    p.e.parts = vec![(0, pose(1.)), (1, pose(2.)), (1, pose(3.))];
    // Its memory is another version's: nothing is touched.
    phone(&p);
    p.g.borrow_mut().shared.insert(9509, JUNK | 38);
    let before = p.g.borrow().shared.clone();
    p.run(5);
    assert!(p.g.borrow().shared == before && p.g.borrow().movie.is_empty());
    phone(&p);
    p.run(2);
    let cells = |p: &Play| p.g.borrow().movie.iter().filter(|(w, a)| w == "SET_DATA_SLOT" && a[0] == "1" && a[1] == "8" && a[4] == "Transformers").count();
    assert_eq!((cells(&p), p.g.borrow().shared[&10112]), (1, JUNK | 1));
    // The home screen is drawn anew: so is ours, once. The story's own tracker in its place stays.
    p.g.borrow_mut().shared.insert(10112, JUNK);
    p.run(5);
    assert_eq!(cells(&p), 2);
    p.g.borrow_mut().movie.clear();
    open_app(&mut p);
    {
        let g = p.g.borrow();
        assert_eq!(g.shared[&9502], JUNK | 1 << 14, "GTA waits no longer, and its other flags stay");
        let rows: Vec<_> = g.movie.iter().filter(|(w, a)| w == "SET_DATA_SLOT" && a[0] == "13").map(|(_, a)| a[3].clone()).collect();
        assert_eq!(rows, ["BumbleBee", "Starscream"]);
    }
    press(&mut p, 173);
    assert_eq!(p.g.borrow().movie.last().unwrap(), &("SET_INPUT_EVENT".to_string(), vec!["3".to_string()]));
    p.g.borrow_mut().lit = 1;
    press(&mut p, 176);
    assert_eq!(p.g.borrow().shared[&21667], JUNK | 3, "the phone is put away");
    p.g.borrow_mut().numbers.remove(&h::GET_NUMBER_OF_THREADS_RUNNING_THE_SCRIPT_WITH_THIS_HASH);
    p.run(10);
    assert!(p.s.active() && p.e.who.last().unwrap() == "Starscream");
    // As the robot: the same one changes nothing, the other one takes his place, the last line ends it.
    for (line, who) in [(1, Some("Starscream")), (0, Some("BumbleBee")), (2, None)] {
        phone(&p);
        open_app(&mut p);
        assert!(p.s.active() && p.g.borrow().movie.iter().any(|(_, a)| a.last().is_some_and(|t| t == "Back to normal")));
        p.g.borrow_mut().lit = line;
        press(&mut p, 176);
        p.g.borrow_mut().numbers.remove(&h::GET_NUMBER_OF_THREADS_RUNNING_THE_SCRIPT_WITH_THIS_HASH);
        p.run(40);
        assert_eq!(p.s.active().then(|| p.e.who.last().unwrap().as_str()), who);
    }
    p.whole();
}
#[test]
fn the_other_key_brings_the_next_one() {
    let (e, mut link) = engine();
    let mut p = Play::new(&mut link, e);
    p.s.cast(both(), 0);
    // While nobody is there it only says who is next.
    p.s.next(p.now);
    p.run(30);
    assert!(p.s.off() && p.g.borrow().said.last().unwrap().contains("Starscream"));
    p.begin();
    assert_eq!(p.e.who.last().unwrap(), "Starscream");
    p.press(60);
    // In place of the one who is there, even while he flies; and round to the first again.
    for name in ["BumbleBee", "Starscream"] {
        p.s.next(p.now);
        p.whole();
        p.run(40);
        assert!(p.s.active() && p.e.who.last().unwrap() == name, "{:?}", p.e.who);
        assert!(p.parts() > 0);
    }
    // The key to end it ends it.
    p.s.next(p.now);
    p.tick(true);
    p.tick(true);
    p.run(200);
    p.tick(true);
    p.whole();
}
#[test]
fn every_way_out_of_the_car_gives_the_player_back() {
    // Its car vanishes, or he is taken out of it: he becomes the robot, never nothing.
    for vanish in [true, false] {
        let (e, mut link) = engine();
        let mut p = Play::driving(&mut link, e);
        let id = p.g.borrow().seat.unwrap();
        { let mut g = p.g.borrow_mut(); g.seat = None; if vanish { g.things.remove(&id); } }
        p.run(40);
        assert!(p.s.active() && p.parts() > 0, "gone: {vanish}");
        p.run(60);
        // The next change finds a car again.
        p.press(60);
        assert!(p.g.borrow().seat.is_some());
        p.tick(true);
        p.whole();
    }
    // A scene of the story begins: GTA keeps player and car together.
    let (e, mut link) = engine();
    let mut p = Play::driving(&mut link, e);
    p.g.borrow_mut().yes.insert(h::IS_CUTSCENE_PLAYING);
    p.run(2);
    assert!(p.s.off() && p.g.borrow().given_away == 1);
    p.g.borrow_mut().yes.remove(&h::IS_CUTSCENE_PLAYING);
    p.run(2);
    p.whole();
    // GTA gives no car: he drives as in the original.
    let (e, mut link) = engine();
    let mut p = Play::new(&mut link, e);
    p.g.borrow_mut().no_cars = true;
    p.begin();
    p.press(80);
    assert!(p.s.active() && p.parts() > 0 && p.g.borrow().seat.is_none() && p.g.borrow().scripted_camera);
    p.tick(true);
    p.whole();
}
#[test]
fn what_gta_does_to_him_reaches_him_and_never_the_player() {
    let (e, mut link) = engine();
    let mut p = Play::new(&mut link, e);
    p.begin();
    p.run(5);
    assert!(p.e.hurt.is_empty(), "hurt by nobody: {:?}", p.e.hurt);
    // A bullet, then something that would have killed the player many times over.
    for (lost, kind) in [(25, 0), (900, 3)] {
        p.g.borrow_mut().things.get_mut(&PED).unwrap().health -= lost;
        p.run(4);
        assert_eq!(std::mem::take(&mut p.e.hurt), [kind], "for {lost}");
        assert!(p.g.borrow().things[&PED].health > 5000);
    }
    p.tick(true);
    p.whole();
}
#[test]
fn his_blows_and_shots_happen_in_gta() {
    let (e, mut link) = engine();
    let mut p = Play::new(&mut link, e);
    let him = p.g.borrow().things[&PED].at;
    p.g.borrow_mut().things.insert(50, person(him + Vec3::Y * 3.));
    p.begin();
    p.run(20);
    assert_eq!(p.e.others, 1, "one person near him; not the player, not his own car");
    // A round of the gun beside someone, one at a wall far off, and the eight pellets of the plasma.
    p.e.blasts.extend([Blast { slot: 0, at: him + Vec3::Y * 4., radius: 2. }, Blast { slot: 0, at: him + Vec3::Y * 40., radius: 2. }]);
    p.e.blasts.extend((0..8).map(|k| Blast { slot: 1, at: him + Vec3::new(k as f32 * 0.3, 20., 0.), radius: 4. }));
    p.e.sheets = vec![Sheet { picture: 0, glows: true, at: [him; 3], uv: [[0.; 2]; 3], colour: [[200, 0, 0, 60], [200, 0, 0, 120], [200, 0, 0, 90]] }];
    p.e.blows.push(Blow { id: 50, damage: 50., at: him + Vec3::Y * 3., from: him });
    // Someone who is gone by then.
    p.e.blows.push(Blow { id: 51, damage: 50., at: him, from: him });
    p.run(10);
    {
        let g = p.g.borrow();
        let hit = &g.things[&50];
        assert!(hit.health < 100 && hit.speed.y > 5., "{hit:?}");
        assert_eq!((g.bullets.len(), g.explosions.len(), g.crimes), (2, 1, 1));
        let (weapon, owner, _, to) = g.bullets[0];
        assert_eq!((weapon, owner), (crate::natives::joaat("WEAPON_COMBATMG"), PED));
        assert!(to.distance(him + Vec3::Y * 3.) < 1.5, "at the one beside it: {to}");
        assert!(g.bullets[1].3.distance(him + Vec3::Y * 40.) < 2.);
        assert_eq!(g.explosions[0].0, PED);
        assert!(g.sheets > 5);
    }
    p.tick(true);
    p.whole();
}
#[test]
fn without_fighting_nobody_can_touch_the_player() {
    let (e, mut link) = engine();
    let (g, n) = gta();
    let s = Script::new(n, Config { fight: false, ..Config::default() }, vec![Model { name: "tf_a".into(), count: 1 }], Pictures::new("tfx", &[]), &mut link, |t| println!("{t}"));
    let mut p = Play { g, e, s, now: 0. };
    p.tick(true);
    p.run(8);
    assert!(p.s.active());
    { let g = p.g.borrow(); let ped = &g.things[&PED]; assert!(!ped.solid && !ped.hurt && ped.health == 200 && g.most == 200); }
    assert_eq!(p.e.others, 0);
    p.tick(true);
    p.whole();
}
impl Play<'_> {
    fn hold(&mut self, keys: &'static [u8], ticks: usize) { for _ in 0..ticks { self.e.answer(); self.now += 0.02; self.s.tick(self.now, &Held(keys), false) } }
    fn put(&self, id: i32, at: Vec3, car: bool) { self.g.borrow_mut().things.insert(id, Thing { car, ..person(at) }); }
    fn thing(&self, id: i32) -> Thing { self.g.borrow().things.get(&id).cloned().unwrap_or_else(|| panic!("{id} has vanished")) }
}
#[test]
fn he_walks_into_people_and_cars_and_nobody_vanishes() {
    for fight in [true, false] {
        let (e, mut link) = engine();
        let (g, n) = gta();
        let s = Script::new(n, Config { fight, ..Config::default() }, vec![Model { name: "tf_a".into(), count: 1 }], Pictures::new("tfx", &[]), &mut link, |t| println!("{t}"));
        let mut p = Play { g, e, s, now: 0. };
        p.e.parts = vec![(0, pose(1.))];
        p.tick(true);
        p.run(8);
        let him = p.e.at;
        // Someone in his way, a parked car beside it, and one that drives at him from behind.
        p.put(50, him + Vec3::new(4., 0.2, 1.), false);
        p.put(51, him + Vec3::new(12., 0., 0.7), true);
        p.put(52, him + Vec3::new(3., 4., 0.7), true);
        p.g.borrow_mut().things.get_mut(&52).unwrap().speed = Vec3::Y * -15.;
        p.e.speed = 7.;
        p.run(110);
        let (man, car, driver) = (p.thing(50), p.thing(51), p.thing(52));
        assert!(man.speed.x > 3. && man.speed.z > 1., "knocked aside: {man:?}");
        assert!(car.speed.x > 1., "pushed: {car:?}");
        assert!(driver.speed.y > -0.5, "stopped at him: {driver:?}");
        assert_eq!(man.health < 200, fight);
        assert!(p.e.seen.others.iter().filter(|o| o.solid).count() == 2, "cars are solid for the library");
        p.e.speed = 0.;
        p.g.borrow_mut().things.retain(|k, _| !(50..60).contains(k));
        p.tick(true);
        p.whole();
    }
}
#[test]
fn a_lock_takes_who_matters() {
    // From the nearest candidates: who is there, and whom it has to be.
    let near = Vec3::new(4., 12., 0.);
    let far = Vec3::new(0.5, 60., 0.);
    for (what, people, cars, takes) in [("the near one, not one far off", vec![(50, near), (51, Vec3::new(9., 60., 0.))], vec![], 50), ("a person, not an empty car", vec![(50, Vec3::new(6., 25., 0.))], vec![(51, Vec3::new(3., 14., 0.))], 50), ("one far off when nobody else is there", vec![(51, far)], vec![], 51)] {
        let (e, mut link) = engine();
        let mut p = Play::new(&mut link, e);
        p.g.borrow_mut().yes.insert(h::IS_VEHICLE_SEAT_FREE);
        let him = p.g.borrow().things[&PED].at;
        for (id, at) in people { p.put(id, him + at, false) }
        for (id, at) in cars { p.put(id, him + at, true) }
        p.begin();
        p.run(10);
        p.hold(b"F", 3);
        let at = p.thing(takes).at;
        assert!(p.e.seen.lock.is_some_and(|l| l.distance(at) < 0.1), "{what}: {:?}", p.e.seen.lock);
        p.g.borrow_mut().things.retain(|k, _| !(50..60).contains(k));
        p.tick(true);
        p.whole();
    }
}
#[test]
fn the_lock_holds_until_it_is_pressed_again_or_the_other_is_dead() {
    let (e, mut link) = engine();
    let mut p = Play::new(&mut link, e);
    let him = p.g.borrow().things[&PED].at;
    p.put(50, him + Vec3::new(0.5, 25., 0.), false);
    p.put(51, him + Vec3::new(-20., 25., 0.), false);
    // Behind him.
    p.put(52, him + Vec3::new(0., -6., 0.), false);
    p.begin();
    p.run(10);
    assert!(p.e.seen.lock.is_none());
    p.hold(b"F", 5);
    p.run(40);
    let at = p.thing(50).at;
    assert!(p.e.seen.lock.is_some_and(|l| l.distance(at) < 0.1), "{:?}", p.e.seen.lock);
    // It follows, a little ahead of who moves.
    { let mut g = p.g.borrow_mut(); let t = g.things.get_mut(&50).unwrap(); t.at.x += 10.; t.speed = Vec3::X * 4.; }
    p.run(5);
    let x = p.thing(50).at.x;
    assert!(p.e.seen.aim.is_some_and(|l| l.x > x + 1. && l.x < x + 5.));
    p.hold(b"F", 5);
    p.run(5);
    assert!(p.e.seen.lock.is_none(), "off again");
    p.hold(b"F", 5);
    p.run(5);
    assert!(p.e.seen.lock.is_some());
    p.g.borrow_mut().things.get_mut(&50).unwrap().health = 0;
    p.run(5);
    assert!(p.e.seen.lock.is_none(), "nobody aims at the dead");
    // A blow without a lock goes for whoever is close, here behind him when he is told to go there.
    p.hold(b"ES", 3);
    let at = p.thing(52).at;
    assert!(p.e.seen.strike.is_some_and(|l| l.distance(at) < 0.1), "{:?}", p.e.seen.strike);
    assert!(p.e.seen.others.iter().any(|o| o.id == 52 && o.near));
    p.g.borrow_mut().things.retain(|k, _| !(50..60).contains(k));
    p.tick(true);
    p.whole();
}
#[test]
fn he_picks_up_people_cars_and_things_and_throws_them() {
    // Things of the street are fixed: how hard a jolt tears them loose (0: none), whether a new piece breaks off then, and the same for a copy.
    type Fixed = Option<(f32, bool)>;
    let all: [(&str, i32, Hold, Fixed, Fixed); 8] = [
        ("a person", 20, Hold::Small, None, None), ("a car", 60, Hold::Block, None, None), ("a loose post", 80, Hold::Pole, None, None),
        ("a fixed post", 81, Hold::Pole, Some((3., false)), None), ("a well fixed post", 82, Hold::Pole, Some((15., false)), None),
        ("a post that breaks off", 83, Hold::Pole, Some((6., true)), None), ("a post only a copy of which moves", 84, Hold::Pole, Some((0., false)), None),
        ("a post that nothing moves", 85, Hold::Pole, Some((0., false)), Some((0., false))),
    ];
    for (name, id, hold, fixed, copies) in all {
        for thrown in [true, false] {
            println!("== {name}, thrown: {thrown}");
            let (e, mut link) = engine();
            let mut p = Play::new(&mut link, e);
            p.begin();
            p.run(20);
            assert!(p.e.seen.offer.is_none(), "{:?}", p.e.seen.offer);
            let him = p.e.at;
            let foot = him + Vec3::Y * 3.;
            {
                let mut g = p.g.borrow_mut();
                g.moves = true;
                g.copies = copies;
                g.things.insert(id, Thing { car: id == 60, health: if id == 60 { 1000 } else { 200 }, ..person(foot) });
                if id >= 80 { g.posts.insert(id); }
                if let Some(f) = fixed { g.fixed.insert(id, f); }
            }
            p.run(30);
            let o = p.e.seen.offer.expect("offered");
            assert_eq!((o.id, o.hold), (id, hold));
            if id == 60 { assert_eq!(p.e.others, 1) }
            // The library has it in his hands, over his head and turned over.
            let hands = him + Vec3::new(0., 0.4, 5.4);
            let grip = |up: f32| Some(Load { id, grip: Some(Pose { position: hands + Vec3::Z * up, rotation: Quat::from_rotation_x(std::f32::consts::PI) }) });
            p.e.load = grip(0.);
            p.run(60);
            let far = |p: &Play, from: Vec3| p.g.borrow().things.iter().filter(|(k, t)| (**k == id || p.g.borrow().posts.contains(k)) && !p.g.borrow().fixed.contains_key(k) | (copies.is_some()) && t.at.z > 31.).map(|(_, t)| t.at.distance(from)).fold(99., f32::min);
            if id == 20 {
                // He tosses them up and catches them.
                for k in 0..150 {
                    let up = (k as f32 * 0.08).sin().max(0.) * 2.;
                    p.e.load = grip(up);
                    p.run(1);
                    let t = p.g.borrow().things[&id].clone();
                    assert!(t.at.distance(hands + Vec3::Z * up) < 0.8 && !t.frozen && t.solid, "in his hand: {t:?}");
                }
                p.e.load = grip(0.);
                p.run(10);
            } else { assert!(far(&p, hands) < 1.2, "in his hands") }
            assert!(p.e.seen.offer.is_none() && p.e.others == 0, "he does not run into what he holds");
            assert!(p.g.borrow().kept.iter().any(|k| *k == id || *k > 100), "GTA may not take it away");
            p.e.load = None;
            p.e.released = vec![(id, thrown)];
            p.run(4);
            let gone: Vec<(i32, Thing)> = p.g.borrow().things.iter().filter(|(k, _)| **k == id || p.g.borrow().posts.contains(k)).map(|(k, t)| (*k, t.clone())).collect();
            assert!(gone.iter().any(|(_, t)| !t.frozen && t.solid));
            assert!(p.g.borrow().crimes > 0 || id >= 80 && !thrown);
            if id == 60 { assert_eq!(gone[0].1.speed.length() > 20., thrown); p.g.borrow_mut().things.get_mut(&id).unwrap().speed = Vec3::ZERO }
            // On its way at once, whoever moves it.
            p.run(6);
            if id != 60 { assert!((far(&p, hands) > 3.) == thrown, "{} m after 0.2 s", far(&p, hands)) }
            p.run(450);
            let g = p.g.borrow();
            assert!(!g.kept.contains(&id), "given back to GTA");
            if id == 20 { assert_eq!(g.things[&id].health < 100, thrown) }
            // Nothing hangs in the air, and only a stump stands where it was.
            for (k, t) in g.things.iter().filter(|(k, t)| (**k == id || g.posts.contains(k)) && !t.car) { assert!(t.at.z < 31.2 || copies.is_some(), "{k}: {t:?}") }
            if id == 83 { assert!(g.things[&id].at.distance(foot) < 0.01) }
            drop(g);
            p.tick(true);
            p.g.borrow_mut().things.remove(&id);
            p.whole();
        }
    }
}
#[test]
fn what_he_holds_is_given_back_however_it_ends() {
    for (name, id) in [("a person", 20), ("a car", 60), ("a post", 80)] {
        for how in ["the key", "a cutscene", "GTA takes it away"] {
            println!("== {name}, {how}");
            let (e, mut link) = engine();
            let mut p = Play::new(&mut link, e);
            p.begin();
            let at = p.e.at + Vec3::Y * 3.;
            p.g.borrow_mut().moves = true;
            p.g.borrow_mut().things.insert(id, Thing { car: id == 60, ..person(at) });
            p.run(20);
            p.e.load = Some(Load { id, grip: Some(pose(12.)) });
            p.run(20);
            match how {
                "the key" => p.tick(true),
                "a cutscene" => { p.g.borrow_mut().yes.insert(h::IS_CUTSCENE_PLAYING); p.run(2); p.g.borrow_mut().yes.remove(&h::IS_CUTSCENE_PLAYING); p.run(2); }
                _ => {
                    p.g.borrow_mut().things.remove(&id);
                    p.run(3);
                    assert!(p.e.seen.lost, "the library hears of it");
                    p.e.load = None;
                    p.run(10);
                    assert!(!p.e.seen.lost && p.s.active());
                    p.tick(true);
                }
            }
            if let Some(t) = p.g.borrow().things.get(&id) { assert!(!t.frozen && t.solid && t.visible && !p.g.borrow().kept.contains(&id), "{t:?}") }
            p.whole();
        }
    }
}
/// A loudspeaker that only writes down.
struct Heard(Rc<RefCell<Vec<String>>>, bool);
impl crate::radio::Speaker for Heard {
    fn play(&mut self, file: &std::path::Path) { self.0.borrow_mut().push(file.file_stem().unwrap().to_string_lossy().into()) }
    fn stop(&mut self) { self.0.borrow_mut().push("stop".into()) }
    fn works(&self) -> bool { self.1 }
}
const TOLD: [&str; 22] = ["vehicle_on_fire", "vehicle_flipped", "arrested", "crash_generic_interrupt", "crash_car", "crash_generic", "car_hit_ped", "get_wanted_level", "vehicle_collide_dog", "vehicle_collide_bird_generic",
    "vehicle_collide_offroad_animal_generic", "vehicle_jump", "near_miss_vehicle", "police_pursuit_false_alarm", "start_car_panic", "chased_by_police", "spot_police", "generic_out_of_my_way", "hurry_up", "turn_radio_on", "turn_radio_off", "driven_fast"];
fn pack() -> Vec<crate::voice::Line> {
    let mut all = vec![];
    for event in TOLD { for (mood, k) in [("normal", 1), ("normal", 2), ("normal", 3), ("angry", 4), ("angry", 5), ("drunk", 6)] {
        all.push(serde_json::json!({ "event": event, "mood": mood, "path": format!("audio/{event}_{k}.wav"), "duration_ms": 1500 }));
    } }
    all.push(serde_json::json!({ "event": "crash_car", "mood": "normal", "path": "../../elsewhere.wav", "duration_ms": 1500 }));
    all.push(serde_json::json!({ "event": "crash_car", "mood": "normal", "path": "C:/elsewhere.wav", "duration_ms": 1500 }));
    let lines = crate::voice::lines(std::path::Path::new("pack"), &serde_json::Value::from(all).to_string()).unwrap();
    // Neither a passenger's nor a drunk's, nor anything outside the pack.
    assert_eq!(lines.len(), 21 * 5);
    lines
}
impl Play<'_> {
    fn speaks(&mut self, works: bool) -> Rc<RefCell<Vec<String>>> {
        let said = Rc::new(RefCell::new(vec![]));
        self.s.voice = Some(crate::voice::Voice::new(pack(), Box::new(Heard(said.clone(), works))));
        said
    }
    fn drive(&mut self, ticks: usize) { for _ in 0..ticks { self.e.answer(); self.now += 0.02; self.s.tick(self.now, &NoKeys, false); self.roll() } }
}
#[test]
fn he_speaks_through_the_radio_when_something_happens() {
    type Do = fn(&mut Play, i32);
    let all: [(&str, Do); 15] = [
        ("crash_car", |p, car| p.g.borrow_mut().things.get_mut(&car).unwrap().speed = Vec3::ZERO),
        ("crash_generic", |p, car| { let mut g = p.g.borrow_mut(); g.things.get_mut(&car).unwrap().speed *= 0.6; g.numbers.insert(h::GET_TIME_SINCE_PLAYER_HIT_VEHICLE, 20); }),
        ("car_hit_ped", |p, car| { let mut g = p.g.borrow_mut(); let at = g.things[&car].at; g.things.insert(20, person(at + Vec3::X * 2.)); g.numbers.insert(h::GET_TIME_SINCE_PLAYER_HIT_PED, 250); }),
        ("vehicle_collide_dog", |p, car| { let mut g = p.g.borrow_mut(); let at = g.things[&car].at; g.things.insert(20, person(at + Vec3::X * 2.)); g.models.insert(20, crate::natives::joaat("a_c_husky")); g.numbers.insert(h::GET_TIME_SINCE_PLAYER_HIT_PED, 250); }),
        ("vehicle_collide_offroad_animal_generic", |p, car| { let mut g = p.g.borrow_mut(); let at = g.things[&car].at; g.things.insert(20, person(at + Vec3::X * 2.)); g.models.insert(20, crate::natives::joaat("a_c_boar")); g.yes.insert(h::HAS_ENTITY_BEEN_DAMAGED_BY_ENTITY); }),
        ("vehicle_jump", |p, _| { p.g.borrow_mut().yes.insert(h::IS_ENTITY_IN_AIR); }),
        ("vehicle_flipped", |p, _| { p.g.borrow_mut().yes.insert(h::IS_ENTITY_UPSIDEDOWN); }),
        ("vehicle_on_fire", |p, _| { p.g.borrow_mut().yes.insert(h::IS_ENTITY_ON_FIRE); }),
        ("get_wanted_level", |p, _| { p.g.borrow_mut().numbers.insert(h::GET_PLAYER_WANTED_LEVEL, 2); }),
        ("arrested", |p, _| p.g.borrow_mut().cuffs = 1),
        ("turn_radio_on", |p, _| { p.g.borrow_mut().numbers.insert(h::GET_PLAYER_RADIO_STATION_INDEX, 3); }),
        ("near_miss_vehicle", |p, car| { let mut g = p.g.borrow_mut(); let t = g.things[&car].clone(); let v = t.speed; g.things.insert(60, Thing { car: true, speed: -v, at: t.at + v.normalize() * 8. + Vec3::new(-v.y, v.x, 0.).normalize() * 2.2, ..person(Vec3::ZERO) }); }),
        ("generic_out_of_my_way", |p, car| { let mut g = p.g.borrow_mut(); let t = g.things[&car].clone(); g.things.insert(20, person(t.at + t.speed.normalize() * 12.)); g.yes.insert(h::IS_PLAYER_PRESSING_HORN); }),
        ("hurry_up", |p, car| { let mut g = p.g.borrow_mut(); let t = g.things[&car].clone(); g.things.insert(60, Thing { car: true, ..person(t.at + t.speed.normalize() * 12.) }); g.yes.insert(h::IS_PLAYER_PRESSING_HORN); }),
        ("spot_police", |p, car| { let mut g = p.g.borrow_mut(); let at = g.things[&car].at; g.things.insert(20, person(at + Vec3::X * 25.)); g.yes.insert(h::IS_PED_IN_ANY_VEHICLE); g.yes.insert(h::IS_PED_IN_ANY_POLICE_VEHICLE); }),
    ];
    for (what, happens) in all {
        println!("== {what}");
        let (e, mut link) = engine();
        let mut p = Play::new(&mut link, e);
        let said = p.speaks(true);
        p.e.speed = 20.;
        p.begin();
        p.press(60);
        let car = p.g.borrow().seat.expect("he drives");
        assert!(!p.g.borrow().things[&PED].visible && p.g.borrow().clear && p.g.borrow().no_pain, "nobody at the wheel");
        p.drive(260);
        assert!(said.borrow().is_empty(), "nothing has happened: {:?}", said.borrow());
        happens(&mut p, car);
        p.drive(60);
        let is: Vec<String> = said.borrow().clone();
        assert!(is.len() == 1 && is[0].starts_with(what) && !is[0].ends_with(['4', '5']), "{is:?}");
        p.tick(true);
        p.g.borrow_mut().things.retain(|k, _| *k != 20 && *k != 60);
        p.whole();
    }
}
#[test]
fn his_lines_replace_the_players_and_never_talk_over_others() {
    let (e, mut link) = engine();
    let mut p = Play::new(&mut link, e);
    let said = p.speaks(true);
    p.e.speed = 20.;
    p.begin();
    p.press(60);
    p.drive(40);
    let car = p.g.borrow().seat.unwrap();
    let crash = |p: &mut Play, to: f32| { { let mut g = p.g.borrow_mut(); let t = g.things.get_mut(&car).unwrap(); t.speed = t.speed.normalize_or(Vec3::Y) * to; } p.drive(12) };
    // GTA lets the player speak: he is silenced, and as nothing is known nothing is said.
    p.g.borrow_mut().yes.insert(h::IS_AMBIENT_SPEECH_PLAYING);
    p.drive(3);
    assert!(p.g.borrow().hushed == 1 && said.borrow().is_empty());
    crash(&mut p, 1.);
    assert_eq!(said.borrow().len(), 1);
    // The next knocks come too soon to be worth a word, unless GTA itself finds one is.
    p.drive(80);
    crash(&mut p, 9.);
    assert_eq!(said.borrow().len(), 1);
    p.g.borrow_mut().yes.insert(h::IS_AMBIENT_SPEECH_PLAYING);
    p.drive(3);
    assert_eq!(said.borrow().len(), 2);
    // On his roof: that matters more, and cuts in.
    p.g.borrow_mut().yes.insert(h::IS_ENTITY_UPSIDEDOWN);
    p.drive(30);
    assert!(said.borrow().len() == 3 && said.borrow()[2].starts_with("vehicle_flipped"));
    // The pause menu cuts him off.
    p.g.borrow_mut().yes.insert(h::IS_PAUSE_MENU_ACTIVE);
    p.drive(5);
    assert_eq!(said.borrow().iter().filter(|s| *s == "stop").count(), 1);
    p.g.borrow_mut().yes.remove(&h::IS_PAUSE_MENU_ACTIVE);
    // While the story speaks he does not.
    p.g.borrow_mut().yes.insert(h::IS_SCRIPTED_CONVERSATION_ONGOING);
    p.drive(600);
    let before = said.borrow().len();
    crash(&mut p, 1.);
    crash(&mut p, 20.);
    assert_eq!(said.borrow().len(), before);
    p.g.borrow_mut().yes.remove(&h::IS_SCRIPTED_CONVERSATION_ONGOING);
    // No line comes twice in a row.
    for k in 0..12 { p.drive(320); crash(&mut p, if k % 2 == 0 { 1. } else { 20. }); }
    let crashes: Vec<String> = said.borrow().iter().filter(|s| s.starts_with("crash_car")).cloned().collect();
    assert!(crashes.len() > 8 && crashes.windows(2).all(|w| w[0] != w[1]), "{crashes:?}");
    // GTA shows the driver again: not for long.
    p.g.borrow_mut().things.get_mut(&PED).unwrap().visible = true;
    p.drive(2);
    assert!(!p.g.borrow().things[&PED].visible);
    // As the robot he is solid stuff again, though unseen, and as himself seen.
    p.press(100);
    assert!(p.g.borrow().seat.is_none() && !p.g.borrow().clear && p.g.borrow().no_pain);
    p.tick(true);
    p.whole();
}
#[test]
fn without_sound_the_player_keeps_his_own_voice() {
    let (e, mut link) = engine();
    let mut p = Play::new(&mut link, e);
    let said = p.speaks(false);
    p.e.speed = 20.;
    p.begin();
    p.press(60);
    p.g.borrow_mut().yes.insert(h::IS_AMBIENT_SPEECH_PLAYING);
    p.drive(30);
    assert!(p.g.borrow().hushed == 0 && !p.g.borrow().no_pain && said.borrow().is_empty());
    p.tick(true);
    p.whole();
}
