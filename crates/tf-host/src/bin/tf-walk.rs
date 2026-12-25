//! `tf-walk <dll> <cache dir> <map> <parts.json> <character> [place]`: the engine on GTA's real collision, without GTA. He stands,
//! runs, jumps, climbs, changes, drives far enough to need new pieces of the map, and changes back.
use glam::{Quat, Vec2, Vec3};
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};
use tf_host::abi::{Input, button as b};
use tf_host::engine::{Carried, Event, Form, Frame, Job, Settings, View, spawn};

const PLACES: [(&str, [f32; 3]); 5] = [
    ("Legion Square", [195., -934., 30.7]),
    ("airport runway", [-1336., -3044., 13.9]),
    ("Vespucci beach", [-1379., -1395., 3.]),
    ("Sandy Shores airfield", [1747., 3273., 41.1]),
    ("Paleto Bay", [-275., 6225., 31.5]),
];
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [dll, cache, map, parts, character, rest @ ..] = args.as_slice() else { panic!("tf-walk <dll> <cache dir> <map> <parts.json> <character> [place]") };
    let models: serde_json::Value = serde_json::from_slice(&std::fs::read(parts).unwrap()).unwrap();
    let gone = models["cars"][character]["gone"].as_array().into_iter().flatten().filter_map(|n| n.as_str().map(String::from)).collect();
    let rotor = models["cars"][character]["rotor"].as_array().into_iter().flatten().filter_map(|n| n.as_str().map(String::from)).collect();
    let pictures = models["effects"][character.as_str()]["pictures"].as_array().into_iter().flatten().filter_map(|n| n.as_str().map(String::from)).collect();
    let models: Vec<String> = models[character].as_array().expect("the character is in the pack").iter().map(|p| p["name"].as_str().unwrap().into()).collect();
    let (jobs, events) = spawn(Settings { library: dll.into(), cache: cache.into(), map: map.into(), character: character.clone(), models, gone, rotor, pictures, volume: 0., jump: 1.25 });
    jobs.send(Job::Load).unwrap();
    println!("loaded in {:.1} s", loop { match wait(&events) { Event::Ready { seconds } => break seconds, e => println!("{e:?}") } });
    let only: Option<usize> = rest.first().map(|r| r.parse().unwrap());
    let mut failures = 0;
    for (n, (name, at)) in PLACES.iter().enumerate().filter(|(n, _)| only.is_none_or(|o| o == *n)) {
        let mut w = Walk { jobs: &jobs, events: &events, epoch: n as u32 + 1, last: Frame::default(), worst: [0.; 3], total: 0., frames: 0, yaw: 0., unknown: 0, trace: std::env::var_os("TF_WALK_TRACE").is_some(), carried: None };
        println!("== {name}");
        jobs.send(Job::Start { epoch: w.epoch, at: Vec3::from(*at), heading: 0. }).unwrap();
        w.take();
        let ok = |what: &str, good: bool, f: &Frame| {
            println!("  {} {what}: {:?} {} at {:.1}, {} parts, {:.1} m/s, {} triangles", if good { "ok  " } else { "FAIL" }, f.form, f.phase, f.position, f.parts.len(), f.velocity.length(), f.triangles);
            !good as i32
        };
        let start = w.last.position;
        println!("  first frame at {start:.2}, {} parts, {}", w.last.parts.len(), w.last.phase);
        w.run(1.5, 0, Vec2::ZERO);
        failures += ok("stands", w.last.position.distance(start) < 0.5 && w.last.form == Form::Robot && w.last.parts.len() > 80, &w.last);
        let ground = w.last.position.z;
        w.run(0.35, b::JUMP, Vec2::ZERO);
        w.run(0.15, 0, Vec2::ZERO);
        failures += ok("jumps", w.last.position.z > ground + 0.5, &w.last);
        w.run(2.5, 0, Vec2::ZERO);
        failures += ok("lands", (w.last.position.z - ground).abs() < 1.5, &w.last);
        // A lap of runs in four directions, leaning on whatever stands there; jumping at walls starts a climb.
        let mut climbed = false;
        for turn in 0..4 {
            w.yaw = turn as f32 * std::f32::consts::FRAC_PI_2;
            let from = w.last.position;
            for _ in 0..4 {
                w.run(1.2, 0, Vec2::Y);
                w.run(0.3, b::JUMP, Vec2::Y);
                climbed |= w.last.phase.contains("climb");
            }
            failures += ok("runs", w.last.position.with_z(0.).distance(from.with_z(0.)) > 2. || climbed, &w.last);
        }
        println!("  climbed: {climbed}");
        // The rest is a car's; `tf-fly` has a jet's.
        if tf_host::body::Body::of(character).flies { w.run(3., 0, Vec2::ZERO); println!("  {} unknown parts", w.unknown); jobs.send(Job::Stop).unwrap(); continue }
        w.run(3., 0, Vec2::ZERO);
        // In a jump he has to be a car before he is down again, and go on falling as he fell.
        let floor = w.last.position.z;
        w.run(0.35, b::JUMP, Vec2::ZERO);
        w.run(0.1, b::TRANSFORM, Vec2::ZERO);
        let (mut frames, mut before) = (6, 0.);
        while w.last.form != Form::Vehicle && frames < 300 {
            before = w.last.velocity.z;
            w.run(0.017, 0, Vec2::ZERO);
            frames += 1;
        }
        let up = w.last.position.z - floor;
        failures += ok(&format!("a car {:.2} s after the key, {up:.1} m up, rising at {before:.1} then {:.1} m/s", frames as f32 / 60., w.last.velocity.z), w.last.form == Form::Vehicle && up > 1. && (w.last.velocity.z - before).abs() < 2., &w.last);
        w.run(3., 0, Vec2::ZERO);
        // On the ground, or on a roof: right on top of something of the map's either way.
        let under = {
            let p = w.last.position;
            let patch = tf_host::world::World::open(map.as_ref()).unwrap().patch(p, 20., 60.);
            [(0., 0.), (1., 0.), (-1., 0.), (0., 1.), (0., -1.)].into_iter().filter_map(|(x, y)| patch.ground(p + Vec3::new(x, y, 1.), 40.)).max_by(f32::total_cmp).map_or(99., |z| p.z - z)
        };
        failures += ok(&format!("lands as a car, {under:.1} m above what lies below"), w.last.form == Form::Vehicle && (w.last.position.z < floor + 1. || under < 0.6), &w.last);
        // From high up: robot, car and robot again before he is down.
        w.carried = Some(Carried { ground: w.last.position + Vec3::Z * 250., rotation: Quat::IDENTITY, velocity: Vec3::ZERO });
        w.run(0.2, 0, Vec2::ZERO);
        w.carried = None;
        for form in [Form::Robot, Form::Vehicle, Form::Robot] {
            w.run(0.1, b::TRANSFORM, Vec2::ZERO);
            let mut frames = 6;
            while w.last.form != form && frames < 300 { w.run(0.017, 0, Vec2::ZERO); frames += 1 }
            failures += ok(&format!("{form:?} {:.2} s after the key, {:.0} m up", frames as f32 / 60., w.last.position.z - floor), w.last.form == form && w.last.position.z > floor + 3., &w.last);
        }
        w.run(4., 0, Vec2::ZERO);
        failures += ok("lands and is a robot again", w.last.form == Form::Robot && (w.last.position.z - w.last.safe.z).abs() < 0.5 && (w.last.position.z - floor).abs() < 15., &w.last);
        w.run(0.1, b::TRANSFORM, Vec2::ZERO);
        w.run(3.5, 0, Vec2::ZERO);
        failures += ok("becomes a car", w.last.form == Form::Vehicle && w.last.parts.len() >= 7, &w.last);
        let (from, mut top) = (w.last.position, 0f32);
        for k in 0..8 {
            w.run(1.5, b::JUMP, Vec2::new(if k % 3 == 2 { 0.5 } else { 0. }, 0.));
            // Against something: back off with the wheels turned.
            if w.last.velocity.length() < 1. { w.run(1.5, b::ATTACK, Vec2::new(0.8, 0.)) }
            top = top.max(w.last.velocity.length());
        }
        failures += ok(&format!("drives {:.0} m, top {top:.0} m/s", w.last.position.distance(from)), top > 5. && w.last.position.is_finite(), &w.last);
        w.run(1.5, b::ATTACK, Vec2::ZERO);
        w.run(0.1, b::TRANSFORM, Vec2::ZERO);
        w.run(4., 0, Vec2::ZERO);
        failures += ok("is a robot again", w.last.form == Form::Robot && w.last.parts.len() > 80, &w.last);
        failures += ok(&format!("safe place {:.1}", w.last.safe), w.last.safe.distance(w.last.position) < 30., &w.last);
        println!("  {} unknown parts; {} frames, mean {:.2} ms, worst library {:.1} world {:.1} whole {:.1} ms", w.unknown, w.frames, w.total / w.frames as f32, w.worst[0], w.worst[1], w.worst[2]);
        jobs.send(Job::Stop).unwrap();
    }
    if only == Some(PLACES.len()) { failures += climb(&jobs, &events, map) }
    println!("{failures} failures");
    // Ends with the library's thread alive, as the game does.
    std::process::exit((failures > 0) as i32);
}
/// Finds tall building walls with open ground in front in GTA's own collision, and climbs them.
fn climb(jobs: &std::sync::mpsc::SyncSender<Job>, events: &Receiver<Event>, map: &str) -> i32 {
    let mut world = tf_host::world::World::open(map.as_ref()).unwrap();
    let (mut tried, mut climbed) = (0, 0);
    for centre in [Vec3::new(195., -934., 40.), Vec3::new(-75., -818., 40.), Vec3::new(-275., 6225., 35.)] {
        let patch = world.patch(centre, 90., 60.);
        let mut here = 0;
        let classes: Vec<u32> = world.triangles(&patch, Vec3::ZERO).iter().map(|t| t.class).collect();
        // First face from the front: distance, class, how much the face looks back.
        let ray = |from: Vec3, dir: Vec3| -> Option<(f32, u32, f32)> {
            patch.faces.iter().zip(&classes).filter_map(|(f, c)| {
                let (e1, e2) = (f.points[1] - f.points[0], f.points[2] - f.points[0]);
                let h = dir.cross(e2);
                let a = e1.dot(h);
                if a.abs() < 1e-7 { return None }
                let s = from - f.points[0];
                let u = s.dot(h) / a;
                let q = s.cross(e1);
                let v = dir.dot(q) / a;
                let t = e2.dot(q) / a;
                (u >= 0. && v >= 0. && u + v <= 1. && t > 0.).then(|| (t, *c, -e1.cross(e2).normalize().dot(dir)))
            }).min_by(|a, b| a.0.total_cmp(&b.0))
        };
        for (f, class) in patch.faces.iter().zip(&classes) {
            if *class != tf_host::abi::terrain::BUILDING { continue }
            let n = (f.points[1] - f.points[0]).cross(f.points[2] - f.points[0]);
            let (lo, hi) = (f.points.iter().map(|p| p.z).fold(f32::MAX, f32::min), f.points.iter().map(|p| p.z).fold(f32::MIN, f32::max));
            let n = n.normalize_or_zero();
            if n.z.abs() > 0.05 || hi - lo < 12. || here == 3 { continue }
            let foot = ((f.points[0] + f.points[1] + f.points[2]) / 3. + n * 9.).with_z(lo + 3.);
            let Some(ground) = patch.ground(foot, 6.) else { continue };
            // Open and level all the way to the wall.
            if !(1..9).all(|k| patch.ground((foot - n * k as f32).with_z(ground + 4.), 6.).is_some_and(|z| (z - ground).abs() < 0.3)) { continue }
            // The original needs a wall as wide as he is: flat for 2.2 m to both sides and up to 9 m.
            let side = n.cross(Vec3::Z);
            let flat = (0..5).all(|k| [-2.2, 0., 2.2].iter().all(|s| {
                ray((foot + side * *s).with_z(ground + 1. + 2. * k as f32), -n).is_some_and(|(t, c, f)| (t - 9.).abs() < 0.4 && c == tf_host::abi::terrain::BUILDING && f > 0.9)
            }));
            if !flat { continue }
            here += 1;
            tried += 1;
            let yaw = n.x.atan2(-n.y);
            let mut w = Walk { jobs, events, epoch: 100 + tried, last: Frame::default(), worst: [0.; 3], total: 0., frames: 0, yaw, unknown: 0, trace: std::env::var_os("TF_WALK_TRACE").is_some(), carried: None };
            jobs.send(Job::Start { epoch: w.epoch, at: foot.with_z(ground + 1.), heading: yaw.to_degrees() }).unwrap();
            w.take();
            let start = w.last.position;
            w.run(0.4, 0, Vec2::Y);
            w.run(0.3, b::JUMP, Vec2::Y);
            let (mut on_wall, mut top) = (false, 0f32);
            for k in 0..16 {
                w.run(0.5, 0, Vec2::Y);
                // As a player would: jump again while pushing against it.
                if !on_wall && k % 3 == 2 { w.run(0.3, b::JUMP, Vec2::Y) }
                on_wall |= w.last.phase.contains("climb");
                top = top.max(w.last.position.z - start.z);
            }
            climbed += on_wall as u32;
            println!("  wall at {:.0}, {:.0} m high: climbed {on_wall}, {top:.1} m up, ends {} at {:.1}", foot, hi - lo, w.last.phase, w.last.position);
            if !on_wall {
                let forward = Vec3::new(-yaw.sin(), yaw.cos(), 0.);
                for up in [1., 3., 5., 7.] {
                    let at = |side: f32| ray(w.last.position.with_z(start.z + up) + n.cross(Vec3::Z) * side - forward, forward).map(|(t, c, f)| format!("{:.1}m class {c} facing {f:.2}", t - 1.));
                    println!("      {up} m up: {:?} | {:?} | {:?}", at(-1.3), at(0.), at(1.3));
                }
            }
            jobs.send(Job::Stop).unwrap();
        }
    }
    println!("climbed {climbed} of {tried}");
    (climbed == 0 || climbed < tried) as i32
}
fn wait(events: &Receiver<Event>) -> Event {
    events.recv_timeout(Duration::from_secs(90)).expect("the engine answers")
}
struct Walk<'a> {
    jobs: &'a std::sync::mpsc::SyncSender<Job>,
    events: &'a Receiver<Event>,
    epoch: u32,
    last: Frame,
    worst: [f32; 3],
    total: f32,
    frames: usize,
    yaw: f32,
    unknown: usize,
    trace: bool,
    /// Where something else holds his car.
    carried: Option<Carried>,
}
impl Walk<'_> {
    fn take(&mut self) {
        loop {
            match wait(self.events) {
                Event::Frame(f) => { self.last = *f; return }
                Event::Failed { text, .. } => { println!("FAILED: {text}"); std::process::exit(1) }
                Event::Note(n) if n.contains("not in the pack") => { self.unknown += 1; println!("  {n}") }
                e => println!("  {e:?}"),
            }
        }
    }
    fn run(&mut self, seconds: f32, buttons: u32, left: Vec2) {
        for _ in 0..(seconds * 60.) as usize {
            let clock = Instant::now();
            let forward = Vec3::new(-self.yaw.sin(), self.yaw.cos(), -0.15).normalize();
            let view = View { eye: self.last.position + Vec3::Z * 4. - forward * 9., forward, fov: 0.9 };
            self.jobs.send(Job::Frame { epoch: self.epoch, time: 0., dt: 1. / 60., input: Input { buttons, left: left.into(), right: [0.; 2] }, view: Some(view), carried: self.carried, around: Default::default() }).unwrap();
            self.take();
            for (w, t) in self.worst.iter_mut().zip(self.last.ms) { *w = w.max(t) }
            self.total += self.last.ms[2];
            if self.trace { println!("    {buttons:4x} {:?} {} z {:.2} vz {:.1}", self.last.form, self.last.phase, self.last.position.z, self.last.velocity.z) }
            self.frames += 1;
            // A quarter of real time, so that disk reads get their share as in a game.
            std::thread::sleep(Duration::from_millis(4).saturating_sub(clock.elapsed()));
        }
    }
}
