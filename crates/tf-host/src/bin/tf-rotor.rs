//! `tf-rotor <dll> <cache dir> <map> <parts.json> <character> [film.json]`: he changes there and back, on the ground and in a jump.
//! In no frame may two rotors be seen, or none. `film.json`: every frame of the first change, to look at.
use glam::Vec3;
use serde_json::json;
use std::time::Duration;
use tf_host::abi::{Input, button as b};
use tf_host::engine::{Event, Form, Frame, Job, Settings, spawn};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [dll, cache, map, parts, character, film @ ..] = args.as_slice() else { panic!("tf-rotor <dll> <cache dir> <map> <parts.json> <character> [film.json]") };
    let pack: serde_json::Value = serde_json::from_slice(&std::fs::read(parts).unwrap()).unwrap();
    let texts = |v: &serde_json::Value| -> Vec<String> { v.as_array().into_iter().flatten().filter_map(|n| n.as_str().map(String::from)).collect() };
    let models: Vec<String> = pack[character].as_array().unwrap().iter().map(|p| p["name"].as_str().unwrap().into()).collect();
    let rotor = texts(&pack["cars"][character]["rotor"]);
    if rotor.len() < 3 { println!("{character} has no rotor"); return }
    let index = |n: &String| models.iter().position(|m| m == n).unwrap_or_else(|| panic!("{n} is not in the pack")) as u32;
    let (gtas, hub, blades): (u32, u32, Vec<u32>) = (index(&rotor[0]), index(&rotor[1]), rotor[2..].iter().map(index).collect());
    let (jobs, events) = spawn(Settings { library: dll.into(), cache: cache.into(), map: map.into(), character: character.clone(), models: models.clone(), gone: texts(&pack["cars"][character]["gone"]), rotor, pictures: vec![], volume: 0., jump: 1.25 });
    let next = || loop {
        match events.recv_timeout(Duration::from_secs(90)).expect("an answer") {
            Event::Frame(f) => return *f,
            Event::Failed { text, .. } => { println!("FAIL {text}"); std::process::exit(1) }
            _ => {}
        }
    };
    jobs.send(Job::Load).unwrap();
    jobs.send(Job::Start { epoch: 1, at: Vec3::new(-1336., -3044., 13.9), heading: 0. }).unwrap();
    next();
    let step = |buttons: u32| -> Frame {
        jobs.send(Job::Frame { epoch: 1, time: 0., dt: 1. / 60., input: Input { buttons, left: [0.; 2], right: [0.; 2] }, view: None, carried: None, around: Default::default() }).unwrap();
        next()
    };
    let (mut bad, mut shots) = (0, vec![]);
    for (way, jumps) in [("on the ground", false), ("in a jump", true)] {
        for _ in 0..90 { step(0); }
        if jumps { for k in 0..24 { step(if k < 6 { b::JUMP } else { 0 }); } }
        for to in [Form::Vehicle, Form::Robot] {
            let mut before: Option<(Vec3, Vec<Vec3>)> = None;
            let mut jump = 0f32;
            let (mut both, mut none, mut frames, mut turned, mut folding, mut after) = (0, 0, 0, 0, 0, 0);
            for k in 0..600 {
                let f = step(if k < 6 { b::TRANSFORM } else { 0 });
                let (big, own) = (f.parts.iter().any(|p| p.0 == gtas), f.parts.iter().filter(|p| blades.contains(&p.0)).count());
                if film.first().is_some() && !jumps { shots.push(json!([format!("{to:?}"), k, f.parts.iter().map(|(m, p)| json!({"name": models[*m as usize], "position": p.position.to_array(), "rotation": p.rotation.to_array()})).collect::<Vec<_>>()])) }
                // His blades among themselves: how far one is from where the nearest was, seen from the hub.
                let hub = f.parts.iter().find(|p| p.0 == hub).map(|p| p.1);
                let tips = hub.map(|h| (h.position, f.parts.iter().filter(|p| blades.contains(&p.0)).map(|p| h.rotation.inverse() * (p.1.position - h.position)).collect::<Vec<_>>())).filter(|t| !t.1.is_empty());
                if let (Some(a), Some(b)) = (&before, &tips) { jump = b.1.iter().map(|t| a.1.iter().map(|o| o.distance(*t)).fold(f32::MAX, f32::min)).fold(jump, f32::max) }
                before = tips;
                // As the vehicle it is one of the vehicle's pieces.
                if f.form == Form::Changing || (to == Form::Robot && f.form == Form::Robot) {
                    frames += 1;
                    both += usize::from(big && own > 0);
                    none += usize::from(!big && own == 0);
                    turned += usize::from(big);
                    folding += usize::from(own > 0 && f.form == Form::Changing);
                }
                if f.form == to { after += 1; if after > 90 { break } }
            }
            // Where one takes over from the other there may be a frame without.
            let good = both == 0 && none <= 2 && frames > 30 && turned > 5 && folding > 5 && after > 30;
            bad += usize::from(!good);
            println!("{} {way}, to {to:?}: {frames} frames; GTA's rotor in {turned}, his blades while he changes in {folding}, both in {both}, none in {none}; his blades jump {jump:.2} m at most", if good { "ok  " } else { "FAIL" });
        }
    }
    if let Some(f) = film.first() { std::fs::write(f, serde_json::to_vec(&shots).unwrap()).unwrap() }
    println!("{bad} FAIL");
    std::process::exit(i32::from(bad > 0));
}
