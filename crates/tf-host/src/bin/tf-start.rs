//! `tf-start <dll> <cache dir> <map> <parts.json> <character> [first] [every]`: he has to come wherever the player calls him.
//! Starts him in streets, yards and under bridges, looking eight ways.
use glam::Vec3;
use std::time::Duration;
use tf_host::engine::{Event, Form, Job, Settings, spawn};

const PLACES: [(&str, [f32; 3]); 6] = [
    ("Franklin's street", [-14.7, -1461.7, 29.6]), ("Legion Square", [195., -934., 30.7]), ("Michael's drive", [-825., 180., 71.]),
    ("Trevor's trailer", [1985., 3815., 32.3]), ("Vinewood Boulevard", [300., 180., 104.]), ("under the Olympic Freeway", [60., -1290., 29.3]),
];
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [dll, cache, map, parts, character, rest @ ..] = args.as_slice() else { panic!("tf-start <dll> <cache dir> <map> <parts.json> <character> [first] [every]") };
    let n = |k: usize, or: usize| rest.get(k).map_or(or, |s| s.parse().unwrap());
    let pack: serde_json::Value = serde_json::from_slice(&std::fs::read(parts).unwrap()).unwrap();
    let models = pack[character].as_array().expect("the character is in the pack").iter().map(|p| p["name"].as_str().unwrap().into()).collect();
    let (jobs, events) = spawn(Settings { library: dll.into(), cache: cache.into(), map: map.into(), character: character.clone(), models, gone: vec![], rotor: vec![], pictures: vec![], volume: 0., jump: 1.25 });
    jobs.send(Job::Load).unwrap();
    let mut bad = 0;
    for k in (n(0, 0)..PLACES.len() * 8).step_by(n(1, 1)) {
        let ((name, at), heading) = (PLACES[k / 8], (k % 8) as f32 * 45.);
        let clock = std::time::Instant::now();
        jobs.send(Job::Start { epoch: k as u32 + 1, at: at.into(), heading }).unwrap();
        let end = loop {
            match events.recv_timeout(Duration::from_secs(60)).expect("the engine answers") {
                Event::Frame(f) => break if f.form == Form::Robot && f.position.distance(Vec3::from(at)) < 30. && !f.dead { Ok(f.position) } else { Err(format!("{:?} {} at {:.1}", f.form, f.phase, f.position)) },
                Event::Failed { text, .. } => break Err(text),
                _ => {}
            }
        };
        bad += i32::from(end.is_err());
        println!("{} {name}, {heading:.0} degrees, {:.1} s: {end:.1?}", if end.is_ok() { "ok  " } else { "FAIL" }, clock.elapsed().as_secs_f32());
    }
    println!("{bad} failures");
    std::process::exit((bad > 0) as i32);
}
