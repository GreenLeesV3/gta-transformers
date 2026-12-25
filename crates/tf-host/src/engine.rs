//! The library on its own thread. The game's script sends one job per frame and gets back where every part goes.
//! A second thread reads GTA's collision, because that waits for the disk.
//! Both threads live until the process ends: the library must stay on one thread, and may not be unloaded.
use crate::abi::{self, Camera, Input, Library, text};
use crate::body::Body;
use crate::effects::{self, Sheet};
use crate::fight::{Around, Blast, Blow, IMPACTS, Load};
use crate::parts::{self, Pose};
use crate::rotor::Rotor;
use crate::space;
use crate::world::{Patch, Reach, World};
use glam::{Mat4, Quat, Vec3};
use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, SyncSender, TryRecvError, channel, sync_channel};
use std::time::{Duration, Instant};

/// How much of the map is held ready around him, and how far he may go before the next piece is read from the disk.
pub const RADIUS: f32 = 120.;
pub const REFRESH: f32 = 30.;
/// The library's own step.
const TICK: f32 = 1. / 30.;
/// Falling with nothing below means a hole in the map once he is under everything there is (GTA's sea floor lies at about -190 m),
/// or after this long: then he goes back to where he last stood. From a tower the ground is only too far down to be held ready.
const LOST: f32 = 10.;
/// One with wings may fall for much longer than that.
const LOST_FLYER: f32 = 90.;
const DEEPEST: f32 = -210.;

#[derive(Clone, Debug)]
pub struct Settings {
    pub library: PathBuf,
    pub cache: PathBuf,
    pub map: PathBuf,
    pub character: String,
    /// The models in the pack; a part's index is its place in this list.
    pub models: Vec<String>,
    /// Parts the pack leaves out on purpose; any other missing one is reported.
    pub gone: Vec<String>,
    /// A helicopter's: the part with GTA's rotor, the one his own blades are hinged to, and the blades. Empty for anyone else.
    pub rotor: Vec<String>,
    /// The textures of his effects in the pack; a sheet's picture is its place in this list, glows have their own.
    pub pictures: Vec<String>,
    /// How loud the original's sounds are, 0 to 1; 0: none.
    pub volume: f32,
    /// Time in the air runs this much faster: 1 is the original's jump.
    pub jump: f32,
}

/// What is another matter for each of them.
#[derive(Clone, Debug)]
pub struct Role { pub character: String, pub models: Vec<String>, pub gone: Vec<String>, pub rotor: Vec<String>, pub pictures: Vec<String> }

pub enum Job {
    /// From the next `Start` on he is this one.
    Become(Box<Role>),
    /// Reads the game and the map. Answers `Ready`.
    Load,
    /// A new session on GTA ground. Everything answered carries `epoch`.
    Start { epoch: u32, at: Vec3, heading: f32 },
    /// `time` comes back with the answer.
    Frame { epoch: u32, time: f64, dt: f32, input: Input, view: Option<View>, carried: Option<Carried>, around: Around },
    /// Ends the session. The library stays loaded.
    Stop,
}
/// Where GTA drives him: his car goes along with GTA's. It means nothing in his other forms.
#[derive(Clone, Copy, Debug)]
pub struct Carried {
    /// The ground under the car.
    pub ground: Vec3,
    pub rotation: Quat,
    pub velocity: Vec3,
}
/// A camera in GTA axes, looking along `forward`.
#[derive(Clone, Copy, Debug)]
pub struct View {
    pub eye: Vec3,
    pub forward: Vec3,
    /// Vertical, radians.
    pub fov: f32,
}
#[derive(Debug)]
pub enum Event {
    Ready { seconds: f32 },
    Frame(Box<Frame>),
    /// The session is over (or never began). The text is for the log.
    Failed { epoch: u32, text: String },
    /// For the log.
    Note(String),
}
#[derive(Clone, Debug, Default)]
pub struct Frame {
    pub epoch: u32,
    pub time: f64,
    /// How he moves on the screen, m/s: to carry him over a late frame.
    pub drift: Vec3,
    /// GTA axes, world positions. Parts not listed are not shown.
    pub parts: Vec<(u32, Pose)>,
    pub position: Vec3,
    pub velocity: Vec3,
    /// GTA degrees.
    pub heading: f32,
    /// How his car lies, when he is one.
    pub rotation: Quat,
    pub form: Form,
    pub phase: String,
    pub dead: bool,
    /// Out of `full`.
    pub health: f32,
    pub full: f32,
    /// What he did to others in this frame.
    pub blows: Vec<Blow>,
    pub shots: usize,
    pub blasts: Vec<Blast>,
    /// What he holds, and what he let go of in this frame: which, and whether he threw it.
    pub load: Option<Load>,
    pub released: Vec<(i32, bool)>,
    /// His weapons' fire, sparks, smoke and dust.
    pub sheets: Vec<Sheet>,
    /// Where a person can stand: under him, or where he last stood.
    pub safe: Vec3,
    /// Library, world and total time of this frame in milliseconds.
    pub ms: [f32; 3],
    /// Handed to the library in this frame; 0 in most.
    pub triangles: usize,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Form { #[default] Robot, Changing, Vehicle }

/// Starts the threads. Jobs beyond these are refused by `try_send`, so a slow library never piles up work.
/// The script asks for up to 24 frames ahead before he changes his form.
pub fn spawn(settings: Settings) -> (SyncSender<Job>, Receiver<Event>) {
    let (jobs, inbox) = sync_channel(32);
    let (events, outbox) = channel();
    std::thread::Builder::new()
        .name("transformers".into())
        // The original's models recurse deeply while loading.
        .stack_size(16 << 20)
        .spawn(move || {
            abi::before_others();
            let mut e = Engine::new(settings, events);
            let mut frames = 0u32;
            loop {
                // GTA stands still, or is busy: nothing of him may go on sounding.
                match inbox.recv_timeout(Duration::from_millis(200)) {
                    Ok(job) => {
                        // Every two minutes too: GTA may be closed with him still there.
                        if matches!(job, Job::Frame { .. }) { frames += 1; if frames % 7200 == 0 { e.heard() } }
                        e.job(job)
                    }
                    Err(RecvTimeoutError::Timeout) => if let Some(l) = &e.library { let _ = l.set_volume(0.); },
                    Err(RecvTimeoutError::Disconnected) => break,
                }
            }
            if let Some(l) = &e.library { let _ = l.close(); }
            // Never return: see the top of this file.
            loop { std::thread::park() }
        })
        .expect("a thread");
    (jobs, outbox)
}

struct Session {
    epoch: u32,
    origin: Vec3,
    /// What is held ready, and the part of it the library has.
    patch: Arc<Patch>,
    reach: Reach,
    /// He is on the field, not on the map.
    field: bool,
    asked: bool,
    safe: Vec3,
    lost: f32,
    looked: u32,
    /// His place at the last two ticks, and the time since the last one. The library's state jumps from tick to tick, its drawing does not.
    ticks: [(Vec3, f32); 2],
    since: f32,
    shown: Option<Vec3>,
    airborne: bool,
    planar: Vec3,
    /// His hands' place at the last two ticks, while he holds something.
    grips: [Option<Mat4>; 2],
    /// Library mesh and mirroring -> joint, model, the part's middle.
    meshes: HashMap<(u32, bool), Vec<(usize, Option<u32>, Vec3)>>,
    /// Library texture and glow -> its picture in the pack; the meshes of effects that never change.
    pictures: HashMap<(u32, bool), Option<u32>>,
    sheets: HashMap<u32, (Vec<abi::Vertex>, Vec<u32>)>,
}
struct Engine {
    settings: Settings,
    body: Body,
    index: HashMap<String, u32>,
    rotor: Option<Rotor>,
    pictures: HashMap<String, u32>,
    events: Sender<Event>,
    library: Option<Library>,
    map: Option<Map>,
    names: Vec<String>,
    session: Option<Session>,
    unknown: BTreeSet<String>,
    draws: Vec<abi::Draw>,
    matrices: Vec<[f32; 16]>,
}
/// The thread that reads the map: a reach goes in, its triangles and the map around come out.
struct Map {
    ask: Sender<(Reach, Vec3)>,
    answer: Receiver<(Reach, Arc<Patch>, Vec<abi::Triangle>)>,
}

fn start_map(root: PathBuf) -> Result<Map, String> {
    let (ask, asked) = channel::<(Reach, Vec3)>();
    let (tell, answer) = channel();
    let (opened, wait) = channel();
    std::thread::Builder::new().name("transformers map".into()).spawn(move || {
        let mut world = match World::open(&root) {
            Ok(w) => { let _ = opened.send(Ok(())); w }
            Err(e) => { let _ = opened.send(Err(e)); return }
        };
        let mut held: Option<Arc<Patch>> = None;
        while let Ok(mut request) = asked.recv() {
            // Only the newest place matters.
            while let Ok(newer) = asked.try_recv() { request = newer }
            let (reach, origin) = request;
            let middle = reach.middle();
            // The whole reach must lie within what is held ready.
            let half = (reach.ahead + reach.around) / 2.;
            let far = |p: &Patch, spare: f32| (p.centre - middle).truncate().abs().max_element() + half > RADIUS - spare || (p.centre.z - reach.from.z).abs() > 40. || reach.from.z - reach.down < p.centre.z - p.depth;
            // He may fall a long way from a jet: with room for the next piece too.
            let depth = 60f32.max(reach.down + 50.);
            let patch = match held.take() { Some(p) if !far(&p, 0.) => p, _ => Arc::new(world.patch(middle, RADIUS, depth)) };
            let triangles = world.reach(&patch, origin, &reach);
            held = Some(patch.clone());
            let close = (patch.centre - middle).truncate().length() < REFRESH;
            if tell.send((reach, patch, triangles)).is_err() { return }
            // Read on while he is still inside.
            if !close { held = Some(Arc::new(world.patch(middle, RADIUS, depth))) }
        }
    }).map_err(|e| e.to_string())?;
    wait.recv().map_err(|_| "the map thread stopped".to_string())??;
    Ok(Map { ask, answer })
}

impl Engine {
    fn new(settings: Settings, events: Sender<Event>) -> Self {
        let mut me = Self { body: Body::default(), index: HashMap::new(), rotor: None, pictures: HashMap::new(), events, library: None, map: None, names: vec![], session: None, unknown: BTreeSet::new(), draws: vec![], matrices: vec![], settings };
        let s = &me.settings;
        me.play(Role { character: s.character.clone(), models: s.models.clone(), gone: s.gone.clone(), rotor: s.rotor.clone(), pictures: s.pictures.clone() });
        me
    }
    fn play(&mut self, role: Role) {
        let places = |names: &[String]| names.iter().enumerate().map(|(i, n)| (n.clone(), i as u32)).collect();
        (self.index, self.pictures, self.body) = (places(&role.models), places(&role.pictures), Body::of(&role.character));
        self.unknown.clear();
        self.rotor = Rotor::new(&role.rotor, |n| self.index.get(n).copied());
        (self.settings.character, self.settings.models, self.settings.gone, self.settings.rotor, self.settings.pictures) = (role.character, role.models, role.gone, role.rotor, role.pictures);
    }
    fn tell(&self, e: Event) {
        let _ = self.events.send(e);
    }
    fn job(&mut self, job: Job) {
        let epoch = match &job { Job::Start { epoch, .. } | Job::Frame { epoch, .. } => *epoch, _ => 0 };
        let done = match job {
            Job::Become(role) => { self.stop(); self.play(*role); Ok(()) }
            Job::Load => self.load(),
            Job::Start { epoch, at, heading } => self.start(epoch, at, heading),
            Job::Frame { epoch, time, dt, input, view, carried, around } => {
                // A frame of a session that has ended already.
                if self.session.as_ref().is_none_or(|s| s.epoch != epoch) { return }
                self.volume(self.settings.volume).and_then(|_| self.frame(dt, input, view, carried, &around)).map(|f| self.tell(Event::Frame(Box::new(Frame { time, ..f }))))
            }
            Job::Stop => { self.stop(); Ok(()) }
        };
        if let Err(text) = done {
            self.stop();
            self.tell(Event::Failed { epoch, text });
        }
    }
    fn volume(&self, v: f32) -> Result<(), String> { self.library.as_ref().map_or(Ok(()), |l| l.set_volume(v)).map_err(|e| e.to_string()) }
    fn heard(&self) {
        // What was to be heard, and whether it reached the loudspeakers.
        if self.session.is_some() && self.settings.volume > 0. && let Some(text) = self.library.as_ref().and_then(|l| l.sounds().ok()) && let Ok(s) = serde_json::from_str::<serde_json::Value>(&text) {
            self.tell(Event::Note(format!("sounds: {} asked for, {} played, {} loops; to the device {} samples, loudest {}; error {}, unknown {}; {}", s["requested"], s["played"], s["loops_started"], s["output"]["pulled"], s["output"]["peak"], s["error"], s["unknown"], s["by_name"])));
        }
    }
    fn stop(&mut self) {
        self.heard();
        if self.session.take().is_some() && let Some(l) = &self.library && let Err(e) = l.close() {
            self.tell(Event::Note(format!("tf_close: {e}")));
        }
    }
    fn load(&mut self) -> Result<(), String> {
        let start = Instant::now();
        if self.library.is_none() {
            let library = Library::load(&self.settings.library).map_err(|e| e.to_string())?;
            let cache = self.settings.cache.to_str().ok_or("the cache folder's name is not plain text")?;
            let _ = std::fs::create_dir_all(cache);
            let names = library.open_game(None, cache).map_err(|e| e.to_string())?;
            self.names = names;
            self.library = Some(library);
        }
        if self.map.is_none() { self.map = Some(start_map(self.settings.map.clone())?) }
        self.tell(Event::Ready { seconds: start.elapsed().as_secs_f32() });
        Ok(())
    }
    fn start(&mut self, epoch: u32, at: Vec3, heading: f32) -> Result<(), String> {
        self.stop();
        let clock = Instant::now();
        if self.library.is_some() && !self.names.iter().any(|n| n.eq_ignore_ascii_case(&self.settings.character)) {
            return Err(format!("Transformers has no character {:?}", self.settings.character));
        }
        let (library, map) = self.library.as_ref().zip(self.map.as_ref()).ok_or("not loaded")?;
        while map.answer.try_recv().is_ok() {}
        map.ask.send((Reach::of(at, Vec3::ZERO, false), at)).map_err(|_| "the map thread stopped")?;
        let (mut reach, patch, mut triangles) = map.answer.recv().map_err(|_| "the map thread stopped")?;
        // Stand him on what the library will stand on; without ground here he would fall for ever.
        let ground = patch.ground(at + Vec3::Z * 1.5, 8.).ok_or("there is no solid ground here in the map data; try outdoors")?;
        let origin = at;
        // He is far bigger than the player: beside a wall or under an awning he would be stuck.
        let here = at.with_z(ground);
        let floor = patch.place_for(here, self.body.wide, self.body.tall + 0.4, 25.).ok_or("there is no room for him here; go to a more open place")?;
        if floor.distance(here) > 0.5 { self.tell(Event::Note(format!("no room at {here:.1}: he starts at {floor:.1}"))) }
        if floor.distance(here) > 4. {
            map.ask.send((Reach::of(floor, Vec3::ZERO, false), at)).map_err(|_| "the map thread stopped")?;
            (reach, _, triangles) = map.answer.recv().map_err(|_| "the map thread stopped")?;
        }
        let error = |e: abi::Error| e.to_string();
        let turned = space::heading_to_tf(heading);
        library.set_volume(0.).map_err(error)?;
        library.open(&self.settings.character, space::to_tf(floor - origin + Vec3::Z * 0.05).to_array(), turned, self.settings.volume > 0.).map_err(error)?;
        self.session = Some(Session {
            epoch, origin, patch, reach, field: false, asked: false, safe: floor, lost: 0., looked: 0,
            ticks: [(floor, heading); 2], since: 0., shown: None, airborne: false, planar: Vec3::ZERO, grips: [None; 2], meshes: HashMap::new(), pictures: HashMap::new(), sheets: HashMap::new(),
        });
        library.set_world(&triangles).map_err(error)?;
        // He starts a little above the ground: let him settle before anyone sees him.
        for _ in 0..15 { self.frame(0.04, Input::default(), None, None, &Around::default())?; }
        let ready = clock.elapsed().as_secs_f32();
        self.field(floor)?;
        self.rehearse()?;
        self.back(floor, turned)?;
        for _ in 0..15 { self.frame(0.04, Input::default(), None, None, &Around::default())?; }
        self.tell(Event::Note(format!("session {epoch} at {at:.1}: {} triangles, ready in {ready:.2} s, rehearsed in {:.2} s", triangles.len(), clock.elapsed().as_secs_f32() - ready)));
        let first = self.frame(0.04, Input::default(), None, None, &Around::default())?;
        self.tell(Event::Frame(Box::new(first)));
        Ok(())
    }
    /// A wide flat field instead of the map: whatever he does while nobody sees him, a house or a bridge is not in his way.
    fn field(&mut self, floor: Vec3) -> Result<(), String> {
        let (library, s) = self.library.as_ref().zip(self.session.as_mut()).ok_or("no session")?;
        const WIDE: f32 = 3000.;
        let [a, b, c, d] = [[-WIDE, -WIDE], [WIDE, -WIDE], [WIDE, WIDE], [-WIDE, WIDE]].map(|[x, y]| space::to_tf(floor - s.origin + Vec3::new(x, y, 0.)).to_array());
        library.set_world(&[[a, b, c], [a, c, d]].map(|vertices| abi::Triangle { vertices, class: abi::terrain::TARMAC })).map_err(|e| e.to_string())?;
        s.field = true;
        Ok(())
    }
    /// Back to the map, and to where he started.
    fn back(&mut self, floor: Vec3, turned: f32) -> Result<(), String> {
        let (library, map) = self.library.as_ref().zip(self.map.as_ref()).ok_or("not loaded")?;
        let s = self.session.as_mut().ok_or("no session")?;
        let stopped = |_| "the map thread stopped".to_string();
        if std::mem::take(&mut s.asked) { map.answer.recv().map_err(|_| stopped(()))?; }
        map.ask.send((Reach::of(floor, Vec3::ZERO, false), s.origin)).map_err(|_| stopped(()))?;
        let (reach, patch, triangles) = map.answer.recv().map_err(|_| stopped(()))?;
        library.set_world(&triangles).map_err(|e| e.to_string())?;
        (s.reach, s.patch, s.field) = (reach, patch, false);
        library.teleport(space::to_tf(floor - s.origin + Vec3::Z * 0.05).to_array(), turned).map_err(|e| e.to_string())?;
        (s.shown, s.safe, s.lost) = (Some(floor), floor, 0.);
        Ok(())
    }
    /// Everything he will need is read once before he is seen: he changes, waits for his wheels, and changes back.
    /// The library reads those the first time they are drawn, and stops for it.
    fn rehearse(&mut self) -> Result<(), String> {
        let press = Input { buttons: abi::button::TRANSFORM, ..Input::default() };
        for (form, wait) in [(Form::Vehicle, 45), (Form::Robot, 10)] {
            for _ in 0..3 { self.frame(TICK, press, None, None, &Around::default())?; }
            let mut there = 0;
            for _ in 0..240 {
                let f = self.frame(TICK, Input::default(), None, None, &Around::default())?;
                there += u32::from(f.form == form);
                if there > wait { break }
                // Its wheels come from a thread of the library, in real time.
                if there > 0 && form == Form::Vehicle { std::thread::sleep(std::time::Duration::from_millis(15)) }
            }
            if there == 0 { return Err(format!("he does not become a {form:?}")) }
        }
        // His weapons too, and until their smoke is gone.
        for (buttons, ticks) in [(abi::button::R2, 25), (0, 20), (abi::button::R1, 25), (0, 110)] {
            for _ in 0..ticks { self.frame(TICK, Input { buttons, ..Input::default() }, None, None, &Around::default())?; }
        }
        Ok(())
    }
    fn frame(&mut self, dt: f32, mut input: Input, view: Option<View>, carried: Option<Carried>, around: &Around) -> Result<Frame, String> {
        let clock = Instant::now();
        let library = self.library.as_ref().ok_or("not loaded")?;
        let map = self.map.as_ref().ok_or("no map")?;
        let s = self.session.as_mut().ok_or("no session")?;
        let error = |e: abi::Error| e.to_string();
        let mut out_triangles = 0;
        // If he comes to the end of what the library has, he waits for the rest rather than fall through.
        let here = s.shown.unwrap_or(s.ticks[1].0);
        let answer = if s.field { Err(TryRecvError::Empty) } else if s.asked && !s.reach.covers(here, 3.) { map.answer.recv_timeout(std::time::Duration::from_secs(5)).map_err(|_| TryRecvError::Disconnected) } else { map.answer.try_recv() };
        match answer {
            Ok((reach, patch, triangles)) => {
                s.asked = false;
                library.set_world(&triangles).map_err(error)?;
                s.patch = patch;
                s.reach = reach;
                out_triangles = triangles.len();
            }
            Err(TryRecvError::Disconnected) => return Err("the map does not answer".into()),
            Err(TryRecvError::Empty) => {}
        }
        let world_ms = clock.elapsed().as_secs_f32() * 1e3;
        // In the air the stick only pushes while he is not faster than on the ground. Without it the port slows him by itself.
        let pace = if s.airborne { self.settings.jump } else { 1. };
        if s.airborne && s.planar.length() * pace > self.body.run { input.left = [0.; 2] }
        let step = (dt * pace).clamp(0., 0.25);
        library.set_input(&input).map_err(error)?;
        let camera = view.map(|v| Camera {
            position: space::to_tf(v.eye - s.origin).to_array(),
            rotation: looking(space::to_tf(v.forward)).to_array(),
            fov: v.fov,
        });
        library.set_camera(camera.as_ref()).map_err(error)?;
        if let Some(c) = carried && c.ground.is_finite() && c.rotation.is_finite() && c.velocity.is_finite() {
            library.carry_vehicle(space::to_tf(c.ground - s.origin).to_array(), space::vehicle_to_tf(c.rotation).to_array(), space::to_tf(c.velocity).to_array()).map_err(error)?;
        }
        let targets: Vec<_> = around.others.iter().filter(|o| o.middle.is_finite()).flat_map(|o| o.targets(s.origin, self.body.fists)).collect();
        library.set_targets(&targets).map_err(error)?;
        let there = |p: Option<Vec3>| p.filter(|a| a.is_finite()).map(|a| space::to_tf(a - s.origin).to_array());
        library.set_aim(there(around.aim), around.solid).map_err(error)?;
        library.set_focus(there(around.lock), there(around.strike)).map_err(error)?;
        library.set_offer(around.offer.filter(|o| o.at.is_finite() && o.half.is_finite()).map(|o| (o.hold as u32, o.id as u32, space::to_tf(o.at - s.origin).to_array(), o.half))).map_err(error)?;
        if around.lost { library.lose_load().map_err(error)? }
        for (kind, from) in &around.hurt {
            library.damage_player(IMPACTS[(*kind).min(IMPACTS.len() - 1)], space::to_tf(*from - s.origin).to_array()).map_err(error)?;
        }
        if around.heal > 0. { library.heal(around.heal).map_err(error)? }
        let ran = library.advance(step).map_err(error)?;
        let state = library.state().map_err(error)?;
        library.draws(&mut self.draws, &mut self.matrices).map_err(error)?;
        let place = |v: [f32; 3]| space::to_gta(v.into()) + s.origin;
        // His shots fly in GTA: what the library's own hit does not count.
        let blows = library.take_hits().map_err(error)?.iter().filter(|h| h.kind != 2 && !text(&h.impact).contains("PROJECTILE"))
            .map(|h| Blow { id: h.target as i32, damage: h.damage, at: place(h.point), from: place(h.from) }).collect();
        let shots = library.take_shots().map_err(error)?.len();
        let blasts = library.take_blasts().map_err(error)?.iter().map(|b| Blast { slot: b.slot as usize, at: place(b.at), radius: b.radius }).collect();
        let released = library.take_released().map_err(error)?.into_iter().map(|(id, thrown)| (id as i32, thrown)).collect();
        let held = library.load_held().map_err(error)?;
        let library_ms = clock.elapsed().as_secs_f32() * 1e3 - world_ms;

        let mut out = vec![];
        for d in self.draws.iter().filter(|d| parts::is_part(d)) {
            let m = |j: usize| self.matrices.get(d.first_matrix as usize + j).map(Mat4::from_cols_array);
            let Some(first) = m(0) else { continue };
            if (0..d.matrix_count as usize).all(|j| m(j).is_none_or(|m| parts::hidden(&m))) { continue }
            let mirrored = parts::mirrors(&first);
            let list = match s.meshes.entry((d.mesh, mirrored)) {
                std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
                std::collections::hash_map::Entry::Vacant(e) => {
                    let (v, i) = library.mesh(d.mesh).map_err(error)?;
                    let mut list = vec![];
                    for p in parts::split(d, &v, &i, mirrored) {
                        let model = self.index.get(&p.name).copied();
                        // Marks on the ground are made to fit the ground, each one new: they come with the effects.
                        if model.is_none() && !self.settings.gone.contains(&p.name) && self.unknown.len() < 40 && self.unknown.insert(p.name.clone()) {
                            let _ = self.events.send(Event::Note(format!("{} is not in the pack ({} corners, mesh {}, mirrored {mirrored}, blend {}, cull {}, model {}, phase {})", p.name, p.positions.len(), d.mesh, d.blend, d.cull, text(&state.model), text(&state.phase))));
                        }
                        list.push((p.joint, model, p.centre));
                    }
                    e.insert(list)
                }
            };
            for (joint, model, centre) in list.iter() {
                if let (Some(model), Some(m)) = (model, m(*joint)) && let Some(mut pose) = parts::pose(&m, mirrored, *centre) {
                    pose.position += s.origin;
                    out.push((*model, pose));
                }
            }
        }

        let mut sheets = vec![];
        let eye = view.map_or(Vec3::from(state.position) + Vec3::Y * 6., |v| space::to_tf(v.eye - s.origin));
        for d in self.draws.iter().filter(|d| !self.pictures.is_empty() && effects::is_effect(d)) {
            let picture = match s.pictures.entry((d.textures[0], effects::glows(d))) {
                std::collections::hash_map::Entry::Occupied(e) => *e.get(),
                std::collections::hash_map::Entry::Vacant(e) => {
                    let name = effects::name(&library.texture(d.textures[0]).map_err(error)?.1) + if effects::glows(d) { "a" } else { "" };
                    let found = self.pictures.get(&name).copied();
                    if found.is_none() && self.unknown.len() < 40 && self.unknown.insert(name.clone()) {
                        let _ = self.events.send(Event::Note(format!("the effect texture {name} is not in the pack (phase {})", text(&state.phase))));
                    }
                    *e.insert(found)
                }
            };
            let (Some(picture), Some(m)) = (picture, self.matrices.get(d.first_matrix as usize)) else { continue };
            let m = Mat4::from_cols_array(m);
            if d.mesh_revision > 0 {
                let (v, i) = library.mesh(d.mesh).map_err(error)?;
                effects::add(&mut sheets, d, &m, &v, &i, picture, eye, s.origin);
            } else {
                let (v, i) = match s.sheets.entry(d.mesh) {
                    std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
                    std::collections::hash_map::Entry::Vacant(e) => e.insert(library.mesh(d.mesh).map_err(error)?),
                };
                effects::add(&mut sheets, d, &m, v, i, picture, eye, s.origin);
            }
        }
        effects::settle(&mut sheets, space::to_gta(eye) + s.origin);

        let exact = space::to_gta(state.position.into()) + s.origin;
        let velocity = space::to_gta(state.velocity.into());
        if !exact.is_finite() { return Err("he has no valid position".into()) }
        let turn = space::heading_to_gta(space::heading_of(Quat::from_array(state.rotation)));
        s.since += step - ran as f32 * TICK;
        if !(-0.001..TICK + 0.001).contains(&s.since) { s.since = s.since.clamp(0., TICK) }
        if ran > 0 {
            // More than one tick at once: where he was one tick ago follows from his speed.
            let before = if ran == 1 { s.ticks[1] } else { (exact - velocity * TICK, s.ticks[1].1) };
            s.ticks = [if before.0.distance(exact) > 8. { (exact, turn) } else { before }, (exact, turn)];
        }
        let part = (s.since / TICK).clamp(0., 1.);
        let grip = held.and_then(|h| h.1).map(|m| Mat4::from_cols_array(&m)).filter(Mat4::is_finite);
        if ran > 0 || grip.is_none() { s.grips = [s.grips[1].filter(|_| grip.is_some()).or(grip), grip] }
        let position = s.ticks[0].0.lerp(s.ticks[1].0, part);
        let heading = s.ticks[0].1 + ((s.ticks[1].1 - s.ticks[0].1 + 180.).rem_euclid(360.) - 180.) * part;
        // His hands move with him, as he is seen now.
        let load = held.map(|(id, _)| Load { id: id as i32, grip: s.grips[0].zip(s.grips[1]).map(|(a, b)| {
            let [(_, qa, pa), (_, qb, pb)] = [a, b].map(|m| m.to_scale_rotation_translation());
            let him = Mat4::from_rotation_translation(Quat::from_rotation_y(space::heading_to_tf(heading)), space::to_tf(position - s.origin));
            let (_, rotation, at) = space::matrix_to_gta(him * Mat4::from_rotation_translation(qa.slerp(qb, part).normalize(), pa.lerp(pb, part))).to_scale_rotation_translation();
            Pose { position: at + s.origin, rotation }
        }) });
        let drift = s.shown.map_or(Vec3::ZERO, |p| (position - p) / dt.max(1e-3));
        let drift = if drift.length() < 90. { drift } else { Vec3::ZERO };
        s.shown = Some(position);
        let phase = text(&state.phase);
        s.airborne = matches!(phase.as_str(), "jump" | "fall");
        s.planar = velocity.with_z(0.);
        let driving = state.body != abi::body::ROBOT;
        // "transform_land": all robot, still falling or skidding.
        let form = match state.body { abi::body::ROBOT => Form::Robot, _ if phase == "transform_land" => Form::Robot, abi::body::TRANSFORMING => Form::Changing, _ if phase.starts_with("to_") => Form::Changing, _ => Form::Vehicle };
        if let Some(r) = &mut self.rotor { r.turn(&mut out, step, form == Form::Changing, form == Form::Vehicle) }
        // Every few frames is enough: it only matters when he falls or leaves.
        s.looked += 1;
        if !s.field && (s.looked % 6 == 1 || s.lost > 0.) {
            match s.patch.ground(position + Vec3::Z * 0.6, 120.) {
                Some(z) => {
                    s.lost = 0.;
                    s.safe = position.with_z(z);
                }
                // In the air as the vehicle he is not falling.
                None if velocity.z < -3. && !(form == Form::Vehicle && self.body.flies) => {
                    s.lost += if s.lost > 0. { dt } else { 1e-3 };
                    if s.lost > if self.body.flies { LOST_FLYER } else { LOST } || position.z < DEEPEST {
                        s.lost = 0.;
                        let back = space::to_tf(s.safe - s.origin + Vec3::Z * 0.5);
                        library.teleport(back.to_array(), space::heading_of(Quat::from_array(state.rotation))).map_err(error)?;
                        let _ = self.events.send(Event::Note(format!("nothing below {position:.1}; back to {:.1}", s.safe)));
                    }
                }
                None => {}
            }
        }
        // Asked for well before he gets there: reading may take a moment.
        if !s.field && !s.asked && !s.reach.covers(exact + velocity * pace * 0.6, 9.) {
            map.ask.send((Reach::of(exact, velocity * pace, driving), s.origin)).map_err(|_| "the map thread stopped")?;
            s.asked = true;
        }
        Ok(Frame {
            epoch: s.epoch,
            time: 0.,
            drift,
            parts: out,
            position,
            velocity,
            heading,
            rotation: space::vehicle_to_gta(Quat::from_array(state.rotation)),
            form,
            phase,
            dead: state.flags & abi::flag::DEAD != 0,
            health: state.health,
            full: state.max_health,
            blows,
            shots,
            blasts,
            load,
            released,
            sheets,
            safe: s.safe,
            ms: [library_ms, world_ms, clock.elapsed().as_secs_f32() * 1e3],
            triangles: out_triangles,
        })
    }
}

/// A camera rotation for a direction, library axes: it looks along its -Z with +Y up.
fn looking(forward: Vec3) -> Quat {
    let z = -forward.normalize_or(Vec3::NEG_Z);
    let x = Vec3::Y.cross(z).normalize_or(Vec3::X);
    Quat::from_mat3(&glam::Mat3::from_cols(x, z.cross(x), z)).normalize()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_view_looks_where_it_should_and_stays_upright() {
        for f in [Vec3::X, Vec3::Z, Vec3::new(0.3, -0.5, -0.8).normalize()] {
            let q = looking(f);
            assert!((q * Vec3::NEG_Z).distance(f) < 1e-5);
            assert!((q * Vec3::X).y.abs() < 1e-5 && (q * Vec3::Y).y > 0.);
        }
        assert!(looking(Vec3::Y).is_finite());
    }
}
