//! What happens in the game, frame by frame: the switch, the parts, the hidden player, and the way back.
//!
//! The one rule above all: `leave` gives the player back whole, and every way out goes through it.
use crate::camera::{Camera, LENT};
use crate::car::Car;
use crate::config::Config;
use crate::controls::{self, Keys};
use crate::fight::Fight;
use crate::phone::{Choice, Phone};
use crate::voice::Voice;
use crate::natives::{Natives, b, f, hash as h, i, joaat};
use glam::Vec3;
use std::collections::VecDeque;
use std::ffi::CString;
use std::sync::mpsc::{Receiver, SyncSender, TrySendError};
use std::time::Instant;
use tf_host::abi::{Input, button};
use tf_host::effects::Sheet;
use tf_host::engine::{Carried, Event, Form, Frame, Job, Role};
use tf_host::fight::Around;

/// The engine's two ends. One per process, for as long as it runs.
pub struct Link {
    pub jobs: SyncSender<Job>,
    pub events: Receiver<Event>,
    pub epoch: u32,
    pub loading: bool,
    pub ready: bool,
    /// It has not answered in time: nothing more is asked of it.
    pub hung: bool,
    /// A `Stop` that did not fit into the queue yet.
    pub stop: bool,
}
impl Link {
    pub fn new((jobs, events): (SyncSender<Job>, Receiver<Event>)) -> Self {
        Self { jobs, events, epoch: 0, loading: false, ready: false, hung: false, stop: false }
    }
    fn end_session(&mut self) {
        self.stop = !self.hung && matches!(self.jobs.try_send(Job::Stop), Err(TrySendError::Full(_)));
    }
}
#[derive(Clone)]
pub struct Model {
    pub name: String,
    pub count: usize,
}
/// One the player can become.
pub struct Part {
    pub name: String,
    pub models: Vec<Model>,
    pub gone: Vec<String>,
    /// A helicopter's rotor, its hub and his own blades, as the engine wants them.
    pub rotor: Vec<String>,
    /// His effects: GTA's dictionary, and the pictures in it.
    pub dictionary: String,
    pub pictures: Vec<String>,
    /// How far GTA's vehicle is ahead of his own, and above it.
    pub offset: [f32; 2],
    /// His radio voice, when there is a pack for it. The one who is on has it in `Script::voice`.
    pub voice: Option<Voice>,
}
struct Props {
    hash: u64,
    count: usize,
    objects: Vec<i32>,
    shown: usize,
}
/// The pictures of his weapons' fire, sparks and smoke: GTA's name for the dictionary, and theirs in it.
pub struct Pictures {
    dictionary: CString,
    names: Vec<CString>,
    ready: bool,
}
impl Pictures {
    pub fn new(dictionary: &str, names: &[String]) -> Self {
        let c = |s: &str| CString::new(s).unwrap_or_default();
        Self { dictionary: c(dictionary), names: names.iter().map(|n| c(n)).collect(), ready: false }
    }
    fn dictionary(&self) -> u64 { self.dictionary.as_ptr() as u64 }
    fn load(&mut self, n: &Natives) {
        if self.names.is_empty() { return }
        // Asked for as long as it is needed: GTA may drop it at any time.
        self.ready = n.is(h::HAS_STREAMED_TEXTURE_DICT_LOADED, &[self.dictionary()]);
        if !self.ready { n.call(h::REQUEST_STREAMED_TEXTURE_DICT, &[self.dictionary(), 0]); }
    }
    fn draw(&self, n: &Natives, sheets: &[Sheet]) {
        if !self.ready { return }
        for s in sheets {
            let Some(name) = self.names.get(s.picture as usize) else { continue };
            let [p, q, r] = s.at;
            let mut args = [0u64; 24];
            for (k, v) in [p.x, p.y, p.z, q.x, q.y, q.z, r.x, r.y, r.z].into_iter().enumerate() { args[k] = f(v) }
            // One colour for the whole triangle: the three-coloured kind is not worth the doubt about its arguments.
            for k in 0..4 { args[9 + k] = s.colour.iter().map(|c| u64::from(c[k])).sum::<u64>() / 3 }
            (args[13], args[14]) = (self.dictionary(), name.as_ptr() as u64);
            for (k, uv) in s.uv.into_iter().enumerate() { (args[15 + 3 * k], args[16 + 3 * k], args[17 + 3 * k]) = (f(uv[0]), f(uv[1]), f(1.)) }
            n.call(h::DRAW_TEXTURED_POLY, &args);
        }
    }
    fn unload(&mut self, n: &Natives) {
        if !self.names.is_empty() { n.call(h::SET_STREAMED_TEXTURE_DICT_AS_NO_LONGER_NEEDED, &[self.dictionary()]); }
        self.ready = false;
    }
}
/// How the player was before.
struct Player {
    ped: i32,
    position: Vec3,
    heading: f32,
    damage: bool,
}
enum State {
    Off,
    Loading { since: f64, asked: Option<f64>, at: Vec3 },
    Active(Box<Active>),
}
struct Active {
    player: Player,
    /// Since when the police have been arresting him, and when that was last shaken off.
    cuffs: Option<[f64; 2]>,
    /// How often they have tried.
    arrests: u32,
    /// How often GTA has shown the driver.
    shows: u32,
    camera: Camera,
    frame: Frame,
    /// The time he is seen at, and the time he has been asked for up to: always a little ahead, so that a stop of the library is not seen.
    play: f64,
    sim: f64,
    /// Finished and not yet shown, oldest first; how many are being worked on, and when the last one came.
    ready: VecDeque<Frame>,
    waiting: usize,
    heard: f64,
    /// His form in the newest frame, seen or not.
    form: Form,
    /// The form he was last seen in, and GTA's car for it: there from the start, hidden until it is his turn.
    seen: Form,
    car: Option<Car>,
    /// Since when he is GTA's car (play time).
    wheel: Option<f64>,
    /// Buttons pressed since the last request.
    pressed: u32,
    change: Change,
    /// When he was last between two forms, in the library's time.
    changing: f64,
    held: bool,
    /// Seconds to be ahead: in general, and for a change of form. Both follow what the library really takes.
    usual: f64,
    stop: f64,
    /// From where the frame has him to where he is now.
    shift: Vec3,
    /// The usual length of a frame.
    pace: f32,
    dead: f32,
    fight: Fight,
}
/// A change of form on its way: when the library was told, in its own time.
#[derive(Clone, Copy, PartialEq)]
enum Change { No, Pressed(f64) }
/// After the way back: a cutscene or a switch may have kept us from finishing it.
struct After {
    ped: i32,
    left: Vec3,
    /// Our own task is still to be taken from him.
    open: bool,
    since: f64,
}
#[derive(Default)]
struct Timing {
    since: f64,
    frames: u32,
    late: u32,
    /// Longest time without news of him, and how unevenly he moved: change of step against step.
    gap: f32,
    steps: [Vec3; 2],
    moved: f32,
    uneven: f32,
    script: f32,
    script_worst: f32,
    engine: f32,
    engine_worst: f32,
    parts: usize,
    sheets: usize,
}
pub struct Script<'a> {
    n: Natives,
    config: Config,
    link: &'a mut Link,
    props: Vec<Props>,
    pictures: Pictures,
    state: State,
    log: Box<dyn FnMut(&str) + 'a>,
    last: f64,
    timing: Timing,
    short: bool,
    after: Option<After>,
    /// How many hitches this session has already written to the log.
    hitches: u32,
    /// And how many of the fight's lines: his side, and the hits on him.
    blows: [u32; 2],
    /// His radio voice, when there is a pack for it; and how many of its lines this session has written to the log.
    pub voice: Option<Voice>,
    /// Everybody in the pack, who is on now, and what the engine still has to be told about him.
    cast: Vec<Part>,
    turn: usize,
    role: Option<Box<Role>>,
    /// Since when the next one waits for his entrance.
    entrance: Option<f64>,
    spoken: u32,
    loaded: bool,
    phone: Phone,
}
const CREATE_PER_FRAME: usize = 16;
/// How long he moves on by himself when nothing is ready.
const COAST: f32 = 0.1;
/// His car waits this far above him, and is brought along only when he is this far away: nobody down there may ever meet it.
const CAR_ABOVE: f32 = 25.;
const CAR_AWAY: f32 = 45.;
/// The most the library may be ahead of the picture. Everything the player does is seen this much later.
const MOST_AHEAD: f64 = 0.4;
/// GTA's name for the task TASK_STAND_STILL gives, and for "there is no such task".
const STAND_STILL: u64 = 0xC572E06A;
/// So long an arrest that cannot be shaken off is put up with (s).
const CUFFED: f64 = 3.;
const FINISHED: i32 = 7;
/// How far up a flyer goes while he changes, and a little more **[18 m, measured]**.
const TAKE_OFF: f32 = 22.;

impl<'a> Script<'a> {
    pub fn new(n: Natives, config: Config, models: Vec<Model>, pictures: Pictures, link: &'a mut Link, log: impl FnMut(&str) + 'a) -> Self {
        let props = props(&models);
        // Left over when GTA restarted the script (another story was loaded).
        link.end_session();
        Self { n, config, link, props, pictures, state: State::Off, log: Box::new(log), last: 0., timing: Timing::default(), short: false, after: None, hitches: 0, blows: [0; 2], voice: None, cast: vec![], turn: 0, role: None, entrance: None, spoken: 0, loaded: false, phone: Phone::default() }
    }
    /// Everybody he can be. `first` is on.
    pub fn cast(&mut self, cast: Vec<Part>, first: usize) {
        (self.cast, self.turn) = (cast, first);
        self.take_part();
    }
    /// From now on he is `turn`. Nothing of the one before may be left.
    fn take_part(&mut self) {
        let Some(p) = self.cast.get_mut(self.turn) else { return };
        self.config.become_(&p.name);
        [self.config.ahead, self.config.up] = p.offset;
        self.voice = p.voice.take();
        (self.props, self.pictures) = (props(&p.models), Pictures::new(&p.dictionary, &p.pictures));
        self.role = Some(Box::new(Role { character: p.name.clone(), models: p.models.iter().map(|m| m.name.clone()).collect(), gone: p.gone.clone(), rotor: p.rotor.clone(), pictures: p.pictures.clone() }));
    }
    /// The key for the next one. If somebody is there, the next one takes his place.
    pub fn next(&mut self, now: f64) {
        if self.cast.len() < 2 { self.n.say("There is nobody else in the parts pack."); return }
        let on = !matches!(self.state, State::Off) || self.entrance.is_some();
        self.leave("");
        self.change((self.turn + 1) % self.cast.len());
        let name = self.config.character.clone();
        if on { self.entrance = Some(now) } else { self.n.say(&format!("{name} is next.")) }
    }
    /// From now on he is another one. Nobody is there now.
    fn change(&mut self, turn: usize) {
        self.cast[self.turn].voice = self.voice.take();
        self.turn = turn;
        self.take_part();
        self.log(&format!("{} is next", self.config.character));
    }
    /// The telephone, and what was chosen on it.
    fn dial(&mut self, now: f64) {
        if !self.config.phone || matches!(self.state, State::Loading { .. }) { return }
        let names: Vec<String> = self.cast.iter().map(|p| p.name.clone()).collect();
        let on = self.active().then_some(self.turn);
        let choice = self.phone.tick(&self.n, now, &names, on);
        for t in std::mem::take(&mut self.phone.notes) { self.log(&t) }
        let Some(choice) = choice else { return };
        self.log(&format!("chosen on the phone: {}", match choice { Choice::Be(who) => &names[who], Choice::Normal => "back to normal" }));
        self.leave("");
        let Choice::Be(who) = choice else { return };
        if who != self.turn { self.change(who) }
        // From one to the other the player needs a moment to stand on his own feet.
        if on.is_some() { self.entrance = Some(now) } else { self.entrance = None; self.begin(now) }
    }
    pub fn active(&self) -> bool { matches!(self.state, State::Active(_)) }
    #[cfg(test)]
    pub fn off(&self) -> bool { matches!(self.state, State::Off) }
    pub fn log(&mut self, text: &str) { (self.log)(text) }

    /// Why he cannot be a Transformer now.
    fn obstacle(&self, starting: bool) -> Option<&'static str> {
        let n = &self.n;
        let player = n.call(h::PLAYER_ID, &[]) as u32 as u64;
        let ped = n.call(h::PLAYER_PED_ID, &[]);
        let p = i(ped);
        if n.is(h::NETWORK_IS_SESSION_STARTED, &[]) { return Some("this mod is for Story Mode only") }
        if !n.exists(ped) || n.is(h::IS_ENTITY_DEAD, &[p, 0]) { return Some("the player is dead") }
        if n.is(h::IS_PLAYER_SWITCH_IN_PROGRESS, &[]) { return Some("the character is being switched") }
        // IS_CUTSCENE_ACTIVE also says yes to one that is only loaded, near a mission's start.
        if n.is(h::IS_CUTSCENE_PLAYING, &[]) { return Some("a cutscene is playing") }
        if !n.is(h::IS_SCREEN_FADED_IN, &[]) { return Some("the screen is dark") }
        // 1: from the raised hands on, 0: only once it is done. While he is a Transformer `resist` sees to the first.
        if n.is(h::IS_PLAYER_BEING_ARRESTED, &[player, b(starting)]) { return Some("the player is being arrested") }
        if !n.is(h::IS_PLAYER_CONTROL_ON, &[player]) { return Some("the game has taken the controls") }
        if starting {
            if n.is(h::IS_PED_IN_ANY_VEHICLE, &[p, 1]) { return Some("get out of the vehicle first") }
            if n.is(h::IS_PED_RAGDOLL, &[p]) { return Some("get up first") }
            if n.call(h::GET_INTERIOR_FROM_ENTITY, &[p]) != 0 { return Some("go outside first: he is far too tall") }
        }
        None
    }

    /// The hidden player stands still at the robot's feet, which the police take for giving up. They may shoot at him, but nobody puts handcuffs on a robot.
    /// False: they will not let go of him.
    fn resist(&mut self, now: f64) -> bool {
        let State::Active(a) = &mut self.state else { return true };
        let n = &self.n;
        n.call(h::PREVENT_ARREST_STATE_THIS_FRAME, &[]);
        let player = n.call(h::PLAYER_ID, &[]) as u32 as u64;
        if !n.is(h::IS_PLAYER_BEING_ARRESTED, &[player, 1]) { a.cuffs = None; return true }
        let [since, last] = a.cuffs.unwrap_or([now, f64::MIN]);
        if now - since > CUFFED { return false }
        a.cuffs = Some([since, last]);
        if now - last < 0.5 { return true }
        a.cuffs = Some([since, now]);
        n.call(h::RESET_PLAYER_ARREST_STATE, &[player]);
        // His hands go down again. At the wheel this would throw him out of the car.
        if a.wheel.is_none() && n.call(h::PLAYER_PED_ID, &[]) == a.player.ped { hold(n, a.player.ped, a.fight.on()) }
        if last == f64::MIN {
            if let Some(v) = &mut self.voice { v.arrest(n, now) }
            a.arrests += 1;
            if a.arrests <= 20 {
                let text = format!("the police try to arrest him ({} stars, {}): shaken off", n.call(h::GET_PLAYER_WANTED_LEVEL, &[player]), if a.wheel.is_some() { "at the wheel" } else { "as the robot" });
                self.log(&text);
            }
        }
        true
    }
    /// GTA itself decides where people stand and what they do.
    fn story(&self) -> bool {
        let n = &self.n;
        n.is(h::IS_CUTSCENE_PLAYING, &[]) || n.is(h::IS_PLAYER_SWITCH_IN_PROGRESS, &[]) || !n.is(h::IS_SCREEN_FADED_IN, &[])
    }
    /// Finishes the way back when a cutscene, a switch or a dark screen is over, and writes down how the player is.
    fn look_after(&mut self, now: f64) {
        let Some(a) = &mut self.after else { return };
        let (ped, p) = (a.ped, i(a.ped));
        if !self.n.exists(ped) { self.after = None; return }
        // Until he is alive again.
        if self.n.is(h::IS_ENTITY_DEAD, &[p, 0]) { return }
        if a.open {
            let left = a.left;
            if self.story() { return }
            // He died with the health of a robot.
            let most = self.n.call(h::GET_PED_MAX_HEALTH, &[p]);
            if self.n.call(h::GET_ENTITY_HEALTH, &[p]) > most { self.n.call(h::SET_ENTITY_HEALTH, &[p, i(most), 0, 0]); }
            if self.n.call(h::GET_SCRIPT_TASK_STATUS, &[p, STAND_STILL]) != FINISHED {
                let here = self.n.vector(h::GET_ENTITY_COORDS, &[p, 1]);
                if here.distance(left) < 3. { self.n.leap(ped, ground_for(&self.n, here - Vec3::Z)) }
                self.n.call(h::CLEAR_PED_TASKS_IMMEDIATELY, &[p]);
            }
            self.after = Some(After { ped, left, open: false, since: now });
        } else if now - a.since > 2. {
            self.after = None;
            let n = &self.n;
            let player = n.call(h::PLAYER_ID, &[]) as u32 as u64;
            let text = format!("two seconds later: controls {}, standing task {}, cutscene loaded {} playing {}, at {:.1}", n.is(h::IS_PLAYER_CONTROL_ON, &[player]),
                n.call(h::GET_SCRIPT_TASK_STATUS, &[p, STAND_STILL]), n.is(h::IS_CUTSCENE_ACTIVE, &[]), n.is(h::IS_CUTSCENE_PLAYING, &[]), n.vector(h::GET_ENTITY_COORDS, &[p, 1]));
            self.log(&text);
        }
    }
    /// One game frame. `now` in seconds, `toggled` when the key was pressed since the last one.
    pub fn tick(&mut self, now: f64, keys: &dyn Keys, toggled: bool) {
        let clock = Instant::now();
        let raw = (now - self.last).max(0.) as f32;
        self.last = now;
        if self.link.stop { self.link.end_session() }
        self.look_after(now);
        self.dial(now);
        match &self.state {
            State::Off => {
                // What is said now is for the log only.
                let _ = self.drain();
                // The player needs a moment to stand on his own feet.
                if toggled { self.entrance = None; self.begin(now) } else if self.entrance.is_some_and(|t| now - t > 0.3) { self.entrance = None; self.begin(now) }
            }
            State::Loading { since, .. } => {
                // A second press right away is impatience, not a change of mind.
                if toggled && now - since > 4. { self.leave("Cancelled.") } else { self.load(now) }
            }
            State::Active(_) => {
                if toggled { self.leave("") } else { self.play(now, raw, keys) }
                if self.active() {
                    let ms = clock.elapsed().as_secs_f32() * 1e3;
                    self.timing.script += ms;
                    self.timing.script_worst = self.timing.script_worst.max(ms);
                }
            }
        }
    }
    /// Takes everything the engine has said: this session's new frames in order, or why there are none.
    fn drain(&mut self) -> Result<Vec<Frame>, String> {
        let mut frames = vec![];
        while let Ok(e) = self.link.events.try_recv() {
            frames.extend(self.hear(e)?);
        }
        Ok(frames)
    }
    fn hear(&mut self, e: Event) -> Result<Option<Frame>, String> {
        match e {
            Event::Ready { seconds } => {
                self.link.ready = true;
                self.log(&format!("the Transformers game and the map are read ({seconds:.1} s)"));
            }
            Event::Frame(f) if f.epoch == self.link.epoch => return Ok(Some(*f)),
            Event::Frame(_) => {}
            Event::Note(text) => self.log(&text),
            Event::Failed { epoch, text } => {
                self.log(&format!("engine, session {epoch}: {text}"));
                if !self.link.ready { self.link.loading = false }
                if epoch == self.link.epoch || epoch == 0 { return Err(text) }
            }
        }
        Ok(None)
    }
    /// GTA's car for him, 0 for none.
    fn model(&self) -> u64 {
        let hash = if self.config.car.is_empty() { 0 } else { joaat(&self.config.car) };
        if hash != 0 && self.n.is(h::IS_MODEL_VALID, &[hash]) { hash } else { 0 }
    }
    fn begin(&mut self, now: f64) {
        if self.link.hung { self.n.say("Transformers stopped answering earlier. Restart the game to use it again."); return }
        if let Some(why) = self.obstacle(true) { self.n.say(&format!("Not now: {why}.")); return }
        for p in &self.props {
            if !self.n.is(h::IS_MODEL_VALID, &[p.hash]) {
                self.log("a model of the pack is unknown to the game: the pack is not mounted (see RageOpenV.log and dlclist.xml)");
                self.n.say("The Transformer's parts are not installed. See GtaTransformers/log.txt.");
                return;
            }
        }
        self.link.epoch += 1;
        self.state = State::Loading { since: now, asked: None, at: Vec3::ZERO };
        let name = self.config.character.clone();
        self.n.say(&format!("{name} is on the way..."));
        self.load(now);
    }
    /// The player plays on as normal until everything is there.
    fn load(&mut self, now: f64) {
        let heard = match self.drain() { Ok(mut f) => f.pop(), Err(why) => return self.leave(&format!("It did not work: {why}")) };
        if let Some(why) = self.obstacle(true) { return self.leave(&format!("Not now: {why}.")) }
        let State::Loading { since, asked, at } = self.state else { return };
        if let Some(frame) = heard && asked.is_some() { return self.enter(frame) }
        if now - since > 90. || asked.is_some_and(|t| now - t > 20.) {
            let missing = self.props.iter().filter(|p| p.objects.len() < p.count).count();
            self.log(&format!("loading took too long: engine ready {}, {missing} models missing, session asked {}", self.link.ready, asked.is_some()));
            return self.leave("Loading took too long. See GtaTransformers/log.txt.");
        }
        if let Some(role) = self.role.take() && let Err(TrySendError::Full(Job::Become(role)) | TrySendError::Disconnected(Job::Become(role))) = self.link.jobs.try_send(Job::Become(role)) {
            self.role = Some(role);
            return;
        }
        if !self.link.ready && !self.link.loading {
            self.link.loading = self.link.jobs.try_send(Job::Load).is_ok();
        }
        let ped = self.n.call(h::PLAYER_PED_ID, &[]);
        let here = self.n.vector(h::GET_ENTITY_COORDS, &[i(ped), 1]);
        let mut room = CREATE_PER_FRAME;
        let mut missing = false;
        for p in self.props.iter_mut().filter(|p| p.objects.len() < p.count) {
            missing = true;
            if !self.n.is(h::HAS_MODEL_LOADED, &[p.hash]) {
                self.n.call(h::REQUEST_MODEL, &[p.hash]);
                continue;
            }
            while p.objects.len() < p.count && room > 0 {
                room -= 1;
                let o = self.n.call(h::CREATE_OBJECT_NO_OFFSET, &[p.hash, f(here.x), f(here.y), f(here.z), 0, 0, 0, 0]);
                // Not made this time (GTA's own limit is full): the time limit above ends the wait.
                if o == 0 { break }
                self.n.visible(o, false);
                self.n.call(h::SET_ENTITY_COLLISION, &[i(o), 0, 0]);
                self.n.call(h::FREEZE_ENTITY_POSITION, &[i(o), 1]);
                p.objects.push(o);
            }
            if p.objects.len() == p.count { self.n.call(h::SET_MODEL_AS_NO_LONGER_NEEDED, &[p.hash]); }
        }
        let car = self.model();
        if car != 0 && !self.n.is(h::HAS_MODEL_LOADED, &[car]) {
            // His original car will do if this one never comes.
            self.n.call(h::REQUEST_MODEL, &[car]);
            if now - since < 15. { return }
        }
        if missing || !self.link.ready { return }
        // While the session is prepared he may walk on; too far, and it starts again.
        if asked.is_some() && here.distance(at) < 4. { return }
        if asked.is_some() { self.link.epoch += 1 }
        let start = Job::Start { epoch: self.link.epoch, at: here - Vec3::Z, heading: self.n.float(h::GET_ENTITY_HEADING, &[i(ped)]) };
        if self.link.jobs.try_send(start).is_ok() {
            self.state = State::Loading { since, asked: Some(now), at: here };
        }
    }
    fn enter(&mut self, frame: Frame) {
        let n = &self.n;
        let ped = n.call(h::PLAYER_PED_ID, &[]);
        let p = i(ped);
        let player = Player {
            ped,
            position: n.vector(h::GET_ENTITY_COORDS, &[p, 1]),
            heading: n.float(h::GET_ENTITY_HEADING, &[p]),
            damage: n.is(h::GET_ENTITY_CAN_BE_DAMAGED, &[p]),
        };
        let yaw = n.vector(h::GET_GAMEPLAY_CAM_ROT, &[2]).z.to_radians();
        let mut camera = Camera::new(if yaw.is_finite() { yaw } else { 0. }, &frame, &self.config.body);
        let fight = Fight::new(n, &self.config, ped, self.props.iter().flat_map(|p| p.objects.iter().copied()), self.last);
        hold(n, ped, fight.on());
        n.call(h::SET_PED_CAN_RAGDOLL, &[p, 0]);
        n.call(h::SET_ENTITY_CAN_BE_DAMAGED, &[p, b(fight.on() && player.damage)]);
        let model = self.model();
        let car = if model != 0 { Car::new(n, model, &self.config, frame.position + Vec3::Z * CAR_ABOVE, frame.heading) } else { None };
        let lacks = car.is_none() && !self.config.car.is_empty();
        n.call(h::SET_POLICE_IGNORE_PLAYER, &[n.call(h::PLAYER_ID, &[]) as u32 as u64, b(!fight.on())]);
        camera.start(n);
        let at = frame.position;
        self.state = State::Active(Box::new(Active { player, cuffs: None, arrests: 0, shows: 0, camera, form: frame.form, frame: Frame { time: self.last, ..frame },
            play: self.last, sim: self.last, ready: VecDeque::new(), waiting: 0, heard: self.last, seen: frame.form, car, wheel: None, pressed: 0, change: Change::No, changing: 0., held: true, usual: 0.02, stop: 0.08,
            shift: Vec3::ZERO, pace: 0.017, dead: 0., fight }));
        if let Some(v) = &mut self.voice { v.begin(&self.n, ped, self.last) }
        self.after = None;
        (self.hitches, self.blows, self.spoken) = (0, [0; 2], 0);
        self.loaded = false;
        self.timing = Timing { since: self.last, steps: [at, Vec3::ZERO], ..Default::default() };
        self.show();
        self.log(&format!("he stands at {at:.1}"));
        if lacks { self.log(&format!("GTA did not give the car {:?}: he drives as in the original", self.config.car.clone())) }
    }
    fn play(&mut self, now: f64, raw: f32, keys: &dyn Keys) {
        let dt = raw.min(0.1);
        let free = self.resist(now);
        if let Some(why) = self.obstacle(false) { return self.leave(&format!("Back to normal: {why}.")) }
        if !free { return self.leave("Back to normal: the police do not let go of him.") }
        let ped = self.n.call(h::PLAYER_PED_ID, &[]);
        let State::Active(a) = &mut self.state else { return };
        if ped != a.player.ped { return self.leave("Back to normal: this is another character.") }
        let paused = self.n.is(h::IS_PAUSE_MENU_ACTIVE, &[]);
        if a.wheel.is_none() { controls::mute(&self.n, self.phone.up) } else if !paused { controls::lend(&self.n, self.config.body.flies) }
        // What was asked for has long been answered: the game never waits for the library.
        let fresh = match self.drain() { Ok(f) => f, Err(why) => return self.leave(&format!("Back to normal: {why}")) };
        let model = self.model();
        let State::Active(a) = &mut self.state else { return };
        self.timing.frames += 1;
        let mut notes = vec![];
        for frame in fresh {
            a.waiting = a.waiting.saturating_sub(1);
            a.heard = now;
            let ms = frame.ms[2];
            self.timing.engine += ms;
            self.timing.engine_worst = self.timing.engine_worst.max(ms);
            self.timing.parts = self.timing.parts.max(frame.parts.len());
            let changing = frame.form != a.form || frame.form == Form::Changing || a.change != Change::No;
            // So much has to be ready to get over the next stop unseen.
            if changing { if ms > 25. { a.stop = (a.stop * 0.95).max(f64::from(ms) * 1.3e-3).clamp(0.04, MOST_AHEAD) } } else { a.usual = (a.usual * 0.999).max(f64::from(ms.min(50.)) * 1.2e-3) }
            if ms > 30. {
                notes.push(format!("the library stopped for {ms:.0} ms (world {:.0}, {} triangles); {} at {:.0} m/s; {:.0} ms were ready", frame.ms[1], frame.triangles, frame.phase, frame.velocity.length(), (a.sim - a.play) * 1e3));
            }
            a.form = frame.form;
            a.ready.push_back(frame);
        }
        if paused { a.heard = now }
        if a.waiting > 0 && now - a.heard > 10. {
            self.link.hung = true;
            return self.leave("Back to normal: the Transformers part does not answer.");
        }
        // Time stands still, and does not have to be made up for.
        if paused {
            if let Some(v) = &mut self.voice { v.quiet(now) }
            return;
        }
        a.play += f64::from(dt);
        let mut c = controls::read(&self.n, keys, &self.config, a.form, dt);
        // The phone in his hand has the buttons; he can still walk.
        if self.phone.up { c.input.buttons = 0 }
        let carried = a.car.as_ref().filter(|car| a.wheel.is_some() && self.n.exists(car.id)).map(|car| car.now(&self.n));
        // GTA drives: the library only hears of the change.
        if a.wheel.is_some() { c.input = Input { buttons: c.input.buttons & button::TRANSFORM, ..Default::default() } }
        a.pace += (dt.clamp(0.004, 0.05) - a.pace) * 0.1;
        // The library hears of it at once. While he changes it works ahead, which hides its stop at the end.
        let wants = c.input.buttons & button::TRANSFORM != 0;
        let idle = match a.change { Change::No => true, Change::Pressed(at) => a.sim - at > 0.5 };
        if wants && !a.held && idle && a.form != Form::Changing {
            let up = a.frame.position + Vec3::Z * 2.;
            if a.wheel.is_some() && a.car.as_ref().is_some_and(|car| !car.room(&self.n)) { self.n.say("There is no room to stand up here.") }
            else if a.wheel.is_none() && self.config.body.flies && self.n.blocked(up, up + Vec3::Z * TAKE_OFF, ped).is_some() { self.n.say("There is no room to take off here.") } else { a.change = Change::Pressed(a.sim) }
        }
        a.held = wants;
        // Up to half a second after he has his other form.
        if a.form == Form::Changing { a.changing = a.sim }
        if let Change::Pressed(at) = a.change && a.sim - at > 0.8 && a.sim - a.changing > 0.9 { a.change = Change::No }
        let hiding = a.change != Change::No || a.form == Form::Changing;
        let ahead = if hiding { a.stop } else { a.usual } + f64::from(a.pace);
        let most = if hiding { 24 } else { 4 };
        // On foot the lock is ours: the original's own knows nothing of GTA's walls.
        let real = c.input;
        if a.form != Form::Vehicle { c.input.buttons &= !button::L1 }
        a.pressed |= c.input.buttons & !button::TRANSFORM;
        let id = a.car.as_ref().filter(|_| a.wheel.is_some()).map(|c| c.id);
        let around = a.fight.before(&self.n, ped, a.car.as_ref().map_or(0, |c| c.id), id, &a.frame, &a.camera.view, a.camera.to_him(), &real, now, dt);
        let mut heal = around.heal;
        while a.sim < a.play + ahead && a.waiting < most {
            // He is asked for in even steps, a little earlier than he is seen.
            let press = matches!(a.change, Change::Pressed(at) if a.sim - at < 0.1);
            let input = Input { buttons: a.pressed | if press { button::TRANSFORM } else { 0 }, ..c.input };
            let time = a.sim + f64::from(a.pace);
            let carried = carried.map(|c| Carried { ground: c.ground + c.velocity * (time - a.play) as f32, ..c });
            match self.link.jobs.try_send(Job::Frame { epoch: self.link.epoch, time, dt: a.pace, input, view: Some(a.camera.view), carried, around: Around { hurt: a.fight.hits(), heal: std::mem::take(&mut heal), ..around.clone() } }) {
                Ok(()) => {}
                Err(TrySendError::Full(_)) => break,
                Err(TrySendError::Disconnected(_)) => return self.leave("Back to normal: the Transformers part has stopped."),
            }
            if a.waiting == 0 { a.heard = now }
            a.waiting += 1;
            a.sim = time;
            a.pressed = c.input.buttons & !button::TRANSFORM;
        }
        // The one nearest to now is shown, moved on by the few milliseconds between.
        while a.ready.front().is_some_and(|f| (f.time - a.play).abs() <= (a.frame.time - a.play).abs()) {
            if let Some(f) = a.ready.pop_front() { a.frame = f; a.fight.after(&self.n, ped, &a.frame, a.shift, now) }
        }
        let behind = (a.play - a.frame.time) as f32;
        if behind > a.pace * 1.5 { self.timing.late += 1 }
        self.timing.gap = self.timing.gap.max(behind);
        // Nothing more is ready: he moves on a little, then stands until there is, and goes on from there without a leap.
        if behind > COAST { a.play = a.frame.time + f64::from(COAST) }
        if let Some(since) = a.wheel {
            let there = a.car.as_ref().is_some_and(|car| car.has(&self.n, ped));
            if a.frame.form != Form::Vehicle || (!there && a.play - since > 0.5) {
                if a.frame.form == Form::Vehicle {
                    notes.push("GTA's car is gone or he was taken out of it: he becomes the robot".into());
                    a.change = Change::Pressed(a.sim);
                }
                a.get_out(&self.n);
            }
        } else if a.frame.form == Form::Vehicle && a.seen == Form::Changing {
            a.get_in(&self.n, model, &self.config);
            if a.wheel.is_none() && model != 0 { notes.push("GTA did not give a car this time: he drives as in the original".into()) }
        }
        a.seen = a.frame.form;
        // Where GTA has him now counts.
        if a.wheel.is_some() && let Some(car) = &mut a.car && self.n.exists(car.id) {
            car.wheels(&self.n);
            let c = car.now(&self.n);
            let ahead = c.rotation * Vec3::Y;
            a.frame = Frame { position: c.ground, safe: if self.config.body.flies { a.frame.safe } else { c.ground }, velocity: c.velocity, heading: (-ahead.x).atan2(ahead.y).to_degrees(), rotation: c.rotation, drift: Vec3::ZERO, dead: a.frame.dead, ..std::mem::take(&mut a.frame) };
        }
        let shift = a.frame.drift * behind.clamp(-0.05, COAST);
        let mut seen = light(&a.frame);
        seen.position += shift;
        a.shift = shift;
        if behind > COAST { notes.push(format!("he stood still for a moment: {} at {:.0} m/s", a.frame.phase, a.frame.velocity.length())) }
        if raw > 0.045 { notes.push(format!("the game itself took {:.0} ms for a frame; {} at {:.0} m/s", raw * 1e3, a.frame.phase, a.frame.velocity.length())) }
        let step = seen.position - self.timing.steps[0];
        if dt > 0. {
            let speed = step / dt;
            if speed.length() < 90. && self.timing.steps[1].length() < 90. {
                self.timing.moved += speed.length();
                self.timing.uneven += (speed - self.timing.steps[1]).length();
            }
            self.timing.steps = [seen.position, speed];
        }
        a.dead = if a.frame.dead { a.dead + dt } else { 0. };
        if a.dead > 3. { return self.leave("Back to normal: he was destroyed.") }
        // Ours goes along until GTA's has taken over.
        if a.wheel.is_none_or(|since| a.play - since < f64::from(LENT) + 0.1) { a.camera.update(&self.n, dt, c.turn, &seen, ped, a.fight.aiming(), a.fight.locked()) }
        a.fight.carry(&self.n, ped, &a.frame, shift, now, dt);
        a.fight.draw(&self.n, &a.frame, dt);
        self.pictures.load(&self.n);
        if a.wheel.is_none() {
            self.pictures.draw(&self.n, &a.frame.sheets);
            self.timing.sheets = self.timing.sheets.max(a.frame.sheets.len());
        }
        if a.wheel.is_some() && self.n.is(h::IS_ENTITY_VISIBLE, &[i(ped)]) {
            Car::hide_driver(&self.n, ped);
            a.shows += 1;
            if a.shows <= 5 { notes.push("GTA shows the driver again: hidden".into()) }
        }
        let mut said = vec![];
        if let Some(v) = &mut self.voice {
            v.watch(&self.n, a.car.as_ref().filter(|_| a.wheel.is_some()).map(|c| c.id), a.frame.position, now);
            said = std::mem::take(&mut v.notes);
        }
        let told = std::mem::take(&mut a.fight.notes);
        self.show();
        if self.config.timing {
            for t in told {
                // Hits on him are many and alike: they must not use up the room of the rest.
                let k = usize::from(t.starts_with("GTA hit him"));
                self.blows[k] += 1;
                if self.blows[k] <= [800, 80][k] { self.log(&t) }
            }
            for t in said {
                self.spoken += 1;
                if self.spoken <= 400 { self.log(&t) }
            }
            for t in notes {
                self.hitches += 1;
                if self.hitches <= 80 { self.log(&t) }
            }
            if !self.loaded && self.n.is(h::IS_CUTSCENE_ACTIVE, &[]) {
                self.loaded = true;
                self.log("GTA has a cutscene loaded, but it is not playing: he stays");
            }
        }
        if self.config.timing && now - self.timing.since > 15. {
            let steps = self.timing.steps;
            let t = std::mem::replace(&mut self.timing, Timing { since: now, steps, ..Default::default() });
            let k = t.frames.max(1) as f32;
            self.log(&format!("{:.0} frames/s; script {:.1} ms (worst {:.0}), library {:.1} ms (worst {:.0}), {} frames late, longest {:.0} ms, uneven {:.0} %, up to {} parts, {} sheets", k / (now - t.since) as f32, t.script / k, t.script_worst, t.engine / k, t.engine_worst, t.late, t.gap * 1e3, t.uneven / t.moved.max(1.) * 100., t.parts, t.sheets));
        }
    }
    /// Every part to its place; the hidden player with him, so that GTA loads the city around him.
    fn show(&mut self) {
        let State::Active(a) = &mut self.state else { return };
        let mut used = vec![0usize; self.props.len()];
        let parts = if a.wheel.is_some() { &[][..] } else { &a.frame.parts[..] };
        for (model, pose) in parts {
            let Some(p) = self.props.get_mut(*model as usize) else { continue };
            let k = used[*model as usize];
            let Some(&object) = p.objects.get(k) else { self.short = true; continue };
            used[*model as usize] += 1;
            if !pose.position.is_finite() || !pose.rotation.is_finite() { continue }
            self.n.place(object, pose.position + a.shift);
            self.n.turn(object, pose.rotation);
            if k >= p.shown { self.n.visible(object, true) }
        }
        for (p, used) in self.props.iter_mut().zip(used) {
            for o in p.objects.iter().take(p.shown).skip(used) { self.n.visible(*o, false) }
            p.shown = used;
        }
        if a.wheel.is_some() { return }
        // The car waits, unseen, high above him.
        if let Some(car) = a.car.as_ref().filter(|c| self.n.exists(c.id)) {
            let above = a.frame.position + Vec3::Z * CAR_ABOVE;
            if self.n.vector(h::GET_ENTITY_COORDS, &[i(car.id), 1]).distance(above) > CAR_AWAY { self.n.leap(car.id, above) }
        }
        self.n.place(a.player.ped, a.frame.position + a.shift + Vec3::Z);
        self.n.call(h::SET_ENTITY_HEADING, &[i(a.player.ped), f(a.frame.heading)]);
    }
    /// The one way out, from any state. Nothing in here may stop half way.
    pub fn leave(&mut self, why: &str) {
        let was = std::mem::replace(&mut self.state, State::Off);
        if matches!(was, State::Off) { return }
        let n = &self.n;
        if let State::Active(mut a) = was {
            n.call(h::RENDER_SCRIPT_CAMS, &[0, 0, 0, 1, 0, 0]);
            if a.camera.id != 0 { n.call(h::DESTROY_CAM, &[i(a.camera.id), 0]); }
            let ped = a.player.ped;
            let p = i(ped);
            a.fight.end(n, ped);
            if n.exists(ped) {
                // In a cutscene or a switch GTA itself decides where people stand; `look_after` does the rest when it is over.
                let story = self.story();
                let dead = n.is(h::IS_ENTITY_DEAD, &[p, 0]);
                let wheel = a.wheel.is_some() && (story || dead);
                if a.wheel.is_some() && !wheel { n.call(h::CLEAR_PED_TASKS_IMMEDIATELY, &[p]); }
                if let Some(car) = a.car.take() { if wheel { car.give_away(n) } else { car.remove(n) } }
                // From the sky down to the street, not from up there.
                let (at, wings) = (a.frame.position, self.config.body.flies);
                let below = if wings && at.is_finite() { n.ground(at + Vec3::Z).map(|z| at.with_z(z)) } else { None };
                let safe = below.or(Some(a.frame.safe).filter(|s| s.is_finite() && *s != Vec3::ZERO)).unwrap_or(a.player.position - Vec3::Z);
                if !story && !wheel { n.leap(ped, ground_for(n, safe)) }
                n.call(h::SET_ENTITY_HEADING, &[p, f(if a.frame.heading.is_finite() { a.frame.heading } else { a.player.heading })]);
                n.call(h::SET_ENTITY_COLLISION, &[p, 1, 1]);
                n.call(h::FREEZE_ENTITY_POSITION, &[p, 0]);
                n.visible(ped, true);
                n.call(h::RESET_ENTITY_ALPHA, &[p]);
                n.call(h::SET_PED_CAN_RAGDOLL, &[p, 1]);
                n.call(h::SET_ENTITY_CAN_BE_DAMAGED, &[p, b(a.player.damage)]);
                n.call(h::SET_PED_CAN_BE_DRAGGED_OUT, &[p, 1]);
                n.call(h::SET_PED_CONFIG_FLAG, &[p, 32, 1]);
                if !wheel { n.call(h::SET_ENTITY_VELOCITY, &[p, 0, 0, 0]); }
                if !story && !dead { n.call(h::CLEAR_PED_TASKS_IMMEDIATELY, &[p]); }
                self.after = Some(After { ped, left: n.vector(h::GET_ENTITY_COORDS, &[p, 1]), open: story || dead, since: self.last });
            }
            if let Some(car) = a.car.take() { car.remove(n) }
            n.call(h::SET_POLICE_IGNORE_PLAYER, &[n.call(h::PLAYER_ID, &[]) as u32 as u64, 0]);
            if let Some(v) = &mut self.voice { v.end(n) }
        }
        self.pictures.unload(&self.n);
        let model = self.model();
        if model != 0 { self.n.call(h::SET_MODEL_AS_NO_LONGER_NEEDED, &[model]); }
        for p in &mut self.props {
            for o in p.objects.drain(..) { if self.n.exists(o) { self.n.delete_object(o) } }
            p.shown = 0;
            self.n.call(h::SET_MODEL_AS_NO_LONGER_NEEDED, &[p.hash]);
        }
        self.link.end_session();
        // Answers still on their way belong to a session that is over.
        self.link.epoch += 1;
        if !why.is_empty() { self.n.say(why) }
        if std::mem::take(&mut self.short) { self.log("some parts were not shown: more of a kind than the pack plans for") }
        self.log(&format!("the player is back{}{why}", if why.is_empty() { "" } else { ": " }));
    }
}
impl Active {
    /// He is a car: from here on it is GTA's.
    fn get_in(&mut self, n: &Natives, model: u64, config: &Config) {
        if model == 0 { return }
        if self.car.as_ref().is_none_or(|c| c.wreck(n)) {
            if let Some(c) = self.car.take() { c.remove(n) }
            self.car = Car::new(n, model, config, self.frame.position + Vec3::Z * CAR_ABOVE, self.frame.heading);
        }
        let Some(car) = &mut self.car else { return };
        car.take_over(n, self.player.ped, self.frame.position, self.frame.rotation, self.frame.velocity);
        self.camera.lend(n, self.frame.heading);
        self.wheel = Some(self.play);
    }
    /// The parts are his again.
    fn get_out(&mut self, n: &Natives) {
        self.wheel = None;
        n.call(h::RESET_ENTITY_ALPHA, &[i(self.player.ped)]);
        hold(n, self.player.ped, self.fight.on());
        match &self.car { Some(c) if !c.wreck(n) => c.park(n), _ => if let Some(c) = self.car.take() { c.remove(n) } }
        self.camera.take_back(n, &self.frame);
    }
}
fn props(models: &[Model]) -> Vec<Props> { models.iter().map(|m| Props { hash: joaat(&m.name), count: m.count, objects: vec![], shown: 0 }).collect() }
/// The player out of sight and out of the way, wherever he was. In a fight he can still be hit: he stands in for the robot.
fn hold(n: &Natives, ped: i32, solid: bool) {
    let p = i(ped);
    n.call(h::CLEAR_PED_TASKS_IMMEDIATELY, &[p]);
    n.call(h::TASK_STAND_STILL, &[p, i(-1)]);
    n.call(h::SET_ENTITY_COLLISION, &[p, b(solid), 1]);
    n.call(h::FREEZE_ENTITY_POSITION, &[p, 1]);
    n.visible(ped, false);
}
/// A frame without its parts, for the camera.
fn light(f: &Frame) -> Frame {
    Frame { position: f.position, velocity: f.velocity, heading: f.heading, form: f.form, ..Default::default() }
}
/// Where a person stands: GTA's own ground if it agrees, and never at the bottom of the sea.
fn ground_for(n: &Natives, safe: Vec3) -> Vec3 {
    let mut p = safe;
    if let Some(z) = n.ground(safe + Vec3::Z * 2.) && (z - safe.z).abs() < 3. { p.z = z }
    if let Some(z) = n.water(p + Vec3::Z * 200.) && z > p.z + 1. { p.z = z - 1. }
    p + Vec3::Z
}
