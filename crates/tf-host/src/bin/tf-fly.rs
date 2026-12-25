//! `tf-fly <dll> <cache dir> <map> <character> [x,y,z]`: a flyer's changes of form as the plugin plays them. How he rises and how fast he is when his
//! jet is finished; whether that jet goes along with the one GTA flies; and that he becomes the robot again high up, low down and standing still.
use glam::{Quat, Vec3};
use std::sync::mpsc::{Receiver, SyncSender};
use std::time::Duration;
use tf_host::abi::{Input, button as b};
use tf_host::engine::{Carried, Event, Form, Frame, Job, Role, Settings, spawn};

struct Run { jobs: SyncSender<Job>, events: Receiver<Event>, last: Box<Frame>, failed: u32 }
impl Run {
    fn next(&self) -> Box<Frame> {
        loop {
            match self.events.recv_timeout(Duration::from_secs(60)).expect("an answer") {
                Event::Frame(f) => return f,
                Event::Failed { text, .. } => { println!("FAILED {text}"); std::process::exit(1) }
                Event::Note(n) if n.contains("not in the pack") => {}
                e => println!("  {e:?}"),
            }
        }
    }
    fn step(&mut self, buttons: u32, carried: Option<Carried>) {
        self.jobs.send(Job::Frame { epoch: 1, time: 0., dt: 1. / 60., input: Input { buttons, left: [0.; 2], right: [0.; 2] }, view: None, carried, around: Default::default() }).unwrap();
        self.last = self.next();
    }
    fn say(&self, k: usize, ground: f32) {
        let f = &self.last;
        println!("  {:5.2} s {:14} {:?} {:6.1} m up, {:5.1} m/s level, {:5.1} up, nose {:4.0}°, roll {:4.0}°", k as f32 / 60., f.phase, f.form, f.position.z - ground, f.velocity.truncate().length(), f.velocity.z, (f.rotation * Vec3::Y).z.asin().to_degrees(), (f.rotation * Vec3::X).z.asin().to_degrees());
    }
    /// Presses the button and waits for a form.
    fn change(&mut self, to: Form, ground: f32, mut carried: Option<Carried>) {
        for k in 0..480 {
            if self.last.form == Form::Changing { carried = None }
            self.step(if k < 6 { b::TRANSFORM } else { 0 }, carried);
            if k % 12 == 0 { self.say(k, ground) }
            if k > 10 && self.last.form == to { self.say(k, ground); return }
        }
        println!("WRONG: he does not become a {to:?}");
        self.failed += 1;
    }
    fn wrong(&mut self, bad: bool, what: String) { if bad { println!("WRONG: {what}"); self.failed += 1 } else { println!("  fine: {what}") } }
}
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [dll, cache, map, character, place @ ..] = args.as_slice() else { panic!("tf-fly <dll> <cache dir> <map> <character> [x,y,z]") };
    let (jobs, events) = spawn(Settings { library: dll.into(), cache: cache.into(), map: map.into(), character: character.clone(), models: vec![], gone: vec![], rotor: vec![], pictures: vec![], volume: 0., jump: 1.25 });
    let at = place.first().map_or(Vec3::new(-1336., -3044., 13.9), |p| { let v: Vec<f32> = p.split(',').map(|n| n.parse().unwrap()).collect(); Vec3::from_slice(&v) });
    jobs.send(Job::Load).unwrap();
    jobs.send(Job::Start { epoch: 1, at, heading: 0. }).unwrap();
    let mut r = Run { jobs, events, last: Box::default(), failed: 0 };
    r.last = r.next();
    let ground = r.last.position.z;
    println!("from the ground:");
    r.change(Form::Vehicle, ground, None);
    println!("GTA flies him, climbing in a turn:");
    let (mut p, mut worst) = (r.last.position, 0f32);
    let start = r.last.rotation;
    for k in 0..240 {
        let t = k as f32 / 60.;
        let rotation = Quat::from_rotation_z(t * 0.4) * start * Quat::from_rotation_y(0.5) * Quat::from_rotation_x(0.2);
        let velocity = rotation * Vec3::Y * 70.;
        p += velocity / 60.;
        r.step(0, Some(Carried { ground: p, rotation, velocity }));
        // The library works in ticks of its own: up to two of them behind.
        if k > 5 { worst = worst.max(r.last.position.distance(p)).max(r.last.rotation.angle_between(rotation) * 10.) }
        if k % 60 == 0 { r.say(k, ground) }
    }
    r.wrong(worst > 70. / 15. + 0.5, format!("his jet is at most {worst:.1} m from GTA's at 70 m/s"));
    let v = r.last.velocity;
    r.wrong(v.length() < 60., format!("he keeps his speed: {:.0} m/s", v.length()));
    println!("the robot, high up:");
    let high = r.last.position;
    r.change(Form::Robot, ground, None);
    let fell = r.last.position.distance(high);
    println!("  {fell:.0} m further on");
    for k in 0..900 { r.step(0, None); if k % 60 == 0 { r.say(k, ground) } if r.last.phase == "ground" || r.last.phase == "idle" { break } }
    r.say(0, ground);
    println!("in a jump:");
    for _ in 0..60 { r.step(0, None) }
    for _ in 0..20 { r.step(b::JUMP, None) }
    r.change(Form::Vehicle, ground, None);
    println!("standing on its wheels, and the robot from there:");
    let foot = Vec3::new(r.last.position.x, r.last.position.y, ground);
    let still = Carried { ground: foot + Vec3::Z * if tf_host::body::Body::of(&character).hovers { 0.1 } else { 1.9 }, rotation: Quat::IDENTITY, velocity: Vec3::ZERO };
    for _ in 0..60 { r.step(0, Some(still)) }
    r.say(0, ground);
    r.change(Form::Robot, ground, Some(still));
    for k in 0..180 { r.step(0, None); if k % 60 == 0 { r.say(k, ground) } }
    let off = r.last.position - foot;
    r.wrong(off.z.abs() > 1. || off.truncate().length() > 12., format!("he stands {:.1} m from there, {:.1} m up", off.truncate().length(), off.z));
    println!("up and away over the city at 95 m/s, then the robot, 600 m up:");
    r.change(Form::Vehicle, ground, Some(still));
    let to = Vec3::new(-250., -900., 640.);
    let mut p = r.last.position;
    while p.distance(to) > 60. {
        let velocity = (to - p).normalize() * 95.;
        let rotation = Quat::from_rotation_z((-velocity.x).atan2(velocity.y)) * Quat::from_rotation_x(velocity.z.atan2(velocity.truncate().length()));
        p += velocity / 60.;
        r.step(0, Some(Carried { ground: p, rotation, velocity }));
    }
    r.say(0, 0.);
    r.change(Form::Robot, 0., None);
    let mut k = 0;
    while k < 3600 && (r.last.velocity.z < -0.5 || k < 60) { r.step(0, None); if k % 120 == 0 { r.say(k, 0.) } k += 1 }
    r.say(k, 0.);
    for _ in 0..180 { r.step(0, None) }
    let (z, away) = (r.last.position.z, r.last.position.truncate().distance(to.truncate()));
    r.wrong(!(20. ..400.).contains(&z) || away > 1500., format!("he fell for {:.1} s and stands at {:.1}, {away:.0} m from where he began to fall", k as f32 / 60., r.last.position));
    println!("the jet again while he falls:");
    r.change(Form::Vehicle, 0., None);
    let up = Carried { ground: r.last.position + Vec3::Z * 300., rotation: Quat::IDENTITY, velocity: Vec3::Y * 60. };
    for _ in 0..30 { r.step(0, Some(up)) }
    r.change(Form::Robot, 0., None);
    for _ in 0..90 { r.step(0, None) }
    r.say(0, 0.);
    let (falling, from) = (r.last.velocity.z, r.last.position.z);
    r.change(Form::Vehicle, 0., None);
    r.wrong(falling > -3. || r.last.position.z < from - 150., format!("he fell at {:.0} m/s and is the jet {:.0} m lower", -falling, from - r.last.position.z));
    println!("another one takes his place:");
    r.jobs.send(Job::Become(Box::new(Role { character: "BumbleBee".into(), models: vec![], gone: vec![], rotor: vec![], pictures: vec![] }))).unwrap();
    r.jobs.send(Job::Start { epoch: 1, at, heading: 0. }).unwrap();
    r.last = r.next();
    r.change(Form::Vehicle, ground, None);
    for _ in 0..60 { r.step(0, None) }
    let z = r.last.position.z - ground;
    r.wrong(z.abs() > 1., format!("BumbleBee is a car, {z:.1} m up"));
    println!("{} wrong", r.failed);
    std::process::exit(i32::from(r.failed > 0));
}
