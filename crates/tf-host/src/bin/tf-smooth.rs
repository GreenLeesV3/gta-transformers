//! `tf-smooth <dll> <cache dir> <map> <parts.json> <character> [x,y,z]`: how evenly he moves from frame to frame, the curve of a jump, and every slow frame.
//! Runs in real time at 60 frames/s, as in the game.
use glam::{Vec2, Vec3};
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};
use tf_host::abi::{Input, button as b};
use tf_host::engine::{Event, Frame, Job, Settings, View, spawn};

fn next(events: &Receiver<Event>) -> Box<Frame> {
    loop {
        match events.recv_timeout(Duration::from_secs(60)).expect("an answer") {
            Event::Frame(f) => return f,
            Event::Failed { text, .. } => { println!("FAILED {text}"); std::process::exit(1) }
            Event::Note(n) if n.contains("not in the pack") => {}
            e => println!("  {e:?}"),
        }
    }
}
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [dll, cache, map, parts, character, place @ ..] = args.as_slice() else { panic!("tf-smooth <dll> <cache dir> <map> <parts.json> <character> [x,y,z]") };
    let models: serde_json::Value = serde_json::from_slice(&std::fs::read(parts).unwrap()).unwrap();
    let gone = models["cars"][character]["gone"].as_array().into_iter().flatten().filter_map(|n| n.as_str().map(String::from)).collect();
    let rotor = models["cars"][character]["rotor"].as_array().into_iter().flatten().filter_map(|n| n.as_str().map(String::from)).collect();
    let pictures = models["effects"][character.as_str()]["pictures"].as_array().into_iter().flatten().filter_map(|n| n.as_str().map(String::from)).collect();
    let models: Vec<String> = models[character].as_array().unwrap().iter().map(|p| p["name"].as_str().unwrap().into()).collect();
    let (jobs, events) = spawn(Settings { library: dll.into(), cache: cache.into(), map: map.into(), character: character.clone(), models, gone, rotor, pictures, volume: 0., jump: 1.25 });
    let at = place.first().map_or(Vec3::new(-1336., -3044., 13.9), |p| { let v: Vec<f32> = p.split(',').map(|n| n.parse().unwrap()).collect(); Vec3::from_slice(&v) });
    jobs.send(Job::Load).unwrap();
    jobs.send(Job::Start { epoch: 1, at, heading: 0. }).unwrap();
    let mut last = next(&events);
    let mut clock = 0f32;
    let mut run = |name: &str, seconds: f32, buttons: u32, left: Vec2, curve: bool| {
        let mut counts = vec![];
        let (mut body, mut part, mut slow, mut path, mut flat) = (vec![], vec![], vec![], vec![], vec![]);
        for _ in 0..(seconds * 60.) as usize {
            let start = Instant::now();
            let view = View { eye: last.position - Vec3::Y * 9. + Vec3::Z * 4., forward: Vec3::Y, fov: 0.9 };
            jobs.send(Job::Frame { epoch: 1, time: 0., dt: 1. / 60., input: Input { buttons, left: left.into(), right: [0.; 2] }, view: Some(view), carried: None, around: Default::default() }).unwrap();
            let f = next(&events);
            clock += 1. / 60.;
            counts.push(f.parts.len());
            body.push((f.position - last.position).truncate().length());
            // The middle of all parts: what the eye follows.
            let middle = |f: &Frame| f.parts.iter().map(|p| p.1.position).sum::<Vec3>() / f.parts.len().max(1) as f32;
            if f.parts.len() == last.parts.len() { part.push((middle(&f) - middle(&last)).truncate().length()) }
            if f.ms[2] > 8. { slow.push(format!("{clock:.1}s: {:.0} ms (world {:.0} for {} triangles, library {:.0})", f.ms[2], f.ms[1], f.triangles, f.ms[0])) }
            path.push((f.position.z, middle(&f).z));
            if curve { flat.push((f.position.truncate(), f.velocity.truncate().length(), f.phase.clone())) }
            last = f;
            std::thread::sleep(Duration::from_micros(16_600).saturating_sub(start.elapsed()));
        }
        // Unevenness: how much one step differs from the next, against the mean step.
        let uneven = |v: &[f32]| { let v = &v[v.len() / 2..]; let mean = v.iter().sum::<f32>() / v.len() as f32; (mean * 60., v.windows(2).map(|w| (w[1] - w[0]).abs()).sum::<f32>() / (v.len() - 1) as f32 / mean.max(1e-4)) };
        let (b, p) = (uneven(&body), uneven(&part));
        let count = |f: fn(usize, usize) -> usize| counts.iter().copied().reduce(f).unwrap();
        println!("{name} ({}-{} parts): position {:.1} m/s, uneven {:.0} %; parts {:.1} m/s, uneven {:.0} %; {} slow frames {}", count(usize::min), count(usize::max), b.0, b.1 * 100., p.0, p.1 * 100., slow.len(), slow.join("; "));
        if curve {
            let ground = path[0].0;
            let up: Vec<_> = path.iter().map(|p| p.0 - ground).collect();
            let peak = up.iter().copied().fold(0., f32::max);
            let at = up.iter().position(|z| *z == peak).unwrap();
            println!("  jump: peak {peak:.2} m after {:.2} s, in the air {:.2} s", at as f32 / 60., up.iter().filter(|z| **z > 0.05).count() as f32 / 60.);
            let air: Vec<_> = flat.iter().zip(&up).filter(|(_, z)| **z > 0.05).map(|(f, _)| f).collect();
            println!("  distance {:.1} m, speed across {}", air.last().unwrap().0.distance(air[0].0), flat.iter().step_by(4).map(|f| format!("{:.0}{}", f.1, &f.2[..1])).collect::<Vec<_>>().join(" "));
            println!("  {}", up.iter().step_by(4).map(|z| format!("{z:.1}")).collect::<Vec<_>>().join(" "));
        }
    };
    run("stand", 1.5, 0, Vec2::ZERO, false);
    run("jump (key held 0.1 s)", 0.1, b::JUMP, Vec2::ZERO, false);
    run("  and after", 3., 0, Vec2::ZERO, true);
    run("jump (key held)", 3., b::JUMP, Vec2::ZERO, true);
    run("stand", 1., 0, Vec2::ZERO, false);
    run("run", 8., 0, Vec2::Y, false);
    run("stand", 1., 0, Vec2::ZERO, false);
    run("start running", 2., 0, Vec2::Y, false);
    run("running jump", 0.15, b::JUMP, Vec2::Y, false);
    run("  and after", 2.5, 0, Vec2::Y, true);
    run("running jump, stick let go", 0.15, b::JUMP, Vec2::Y, false);
    run("  and after", 2.5, 0, Vec2::ZERO, true);
    run("change", 0.1, b::TRANSFORM, Vec2::ZERO, false);
    run("  and after", 3., 0, Vec2::ZERO, false);
    run("drive", 8., b::JUMP, Vec2::ZERO, false);
    std::process::exit(0);
}
