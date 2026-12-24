//! `tf-fight <dll> <cache dir> <character> <parts.json> <blows|shots|hurt>`: what the library does in a fight, on flat ground: his blows
//! at people, his shots at what the host aims at, and what each kind of hit does to him, as a robot and as a car.
use glam::Vec3;
use std::collections::BTreeSet;
use tf_host::abi::*;
use tf_host::{fight, parts};

struct F { l: Library, t: u32, targets: Vec<Target>, solid: bool, focus: [Option<Vec3>; 2], blasts: Vec<(u32, Blast)>, trace: Vec<(Vec3, f32)>, meshes: BTreeSet<(u32, bool)>, models: BTreeSet<String>, unknown: BTreeSet<String>, aim: Option<Vec3>, hits: Vec<Hit>, shots: Vec<Shot> }
impl F {
    fn step(&mut self, buttons: u32) -> State {
        self.l.set_targets(&self.targets).unwrap();
        self.l.set_aim(self.aim.map(|a| a.to_array()), self.solid).unwrap();
        self.l.set_focus(self.focus[0].map(|a| a.to_array()), self.focus[1].map(|a| a.to_array())).unwrap();
        self.l.set_input(&Input { buttons, ..Default::default() }).unwrap();
        self.l.advance(1. / 30.).unwrap();
        self.t += 1;
        let s = self.l.state().unwrap();
        self.hits.extend(self.l.take_hits().unwrap());
        self.shots.extend(self.l.take_shots().unwrap());
        let t = self.t; self.blasts.extend(self.l.take_blasts().unwrap().into_iter().map(|b| (t, b)));
        self.trace.push((s.position.into(), 0.));
        let (mut d, mut m) = (vec![], vec![]);
        self.l.draws(&mut d, &mut m).unwrap();
        for d in d.iter().filter(|d| parts::is_part(d)) {
            if m[d.first_matrix as usize..][..d.matrix_count as usize].iter().all(|m| parts::hidden(&glam::Mat4::from_cols_array(m))) { continue }
            let mirrored = parts::mirrors(&glam::Mat4::from_cols_array(&m[d.first_matrix as usize]));
            if self.meshes.insert((d.mesh, mirrored)) {
                let (v, i) = self.l.mesh(d.mesh).unwrap();
                for p in parts::split(d, &v, &i, mirrored) { if !self.models.contains(&p.name) && self.unknown.insert(p.name.clone()) { println!("    {}: {} is not in the pack ({} corners, revision {}, {:.1} m big)", text(&s.phase), p.name, p.positions.len(), d.mesh_revision, p.positions.iter().copied().reduce(Vec3::max).unwrap_or_default() - p.positions.iter().copied().reduce(Vec3::min).unwrap_or_default()) } }
            }
        }
        s
    }
    fn run(&mut self, n: usize, buttons: u32) -> State { let mut s = self.step(buttons); for _ in 1..n { s = self.step(buttons) } s }
    fn home(&mut self) { self.targets.clear(); self.aim = None; self.solid = false; self.focus = [None; 2]; self.run(45, 0); self.l.teleport([0., 0.05, 0.], 0.).unwrap(); self.run(10, 0); self.hits.clear(); self.shots.clear(); self.blasts.clear(); self.trace.clear(); }
}
fn main() {
    // The library stays on a thread that never ends, as in the game.
    let (done, end) = std::sync::mpsc::channel();
    std::thread::Builder::new().stack_size(16 << 20).spawn(move || { let bad = all(); done.send(bad).unwrap(); loop { std::thread::park() } }).unwrap();
    std::process::exit(end.recv().map_or(2, |bad| i32::from(bad > 0)));
}
fn all() -> i32 {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let l = Library::load(a[0].as_ref()).unwrap();
    l.open_game(None, &a[1]).unwrap();
    l.open(&a[2], [0., 0.05, 0.], 0., false).unwrap();
    let pack: serde_json::Value = serde_json::from_slice(&std::fs::read(&a[3]).unwrap()).unwrap();
    let mut models: BTreeSet<String> = pack[&a[2]].as_array().unwrap().iter().map(|p| p["name"].as_str().unwrap().into()).collect();
    models.extend(pack["cars"][&a[2]]["gone"].as_array().into_iter().flatten().filter_map(|n| n.as_str().map(String::from)));
    let mut f = F { l, t: 0, targets: vec![], solid: false, focus: [None; 2], blasts: vec![], trace: vec![], meshes: BTreeSet::new(), models, unknown: BTreeSet::new(), aim: None, hits: vec![], shots: vec![] };
    f.run(60, 0);
    let fists = tf_host::body::Body::of(&a[2]).fists;
    let mut bad = 0;
    let mut ok = |what: String, good: bool| { println!("  {} {what}", if good { "ok  " } else { "FAIL" }); bad += i32::from(!good) };
    match a[4].as_str() {
        "blows" => for car in [false, true] { for (x, y) in [(0f32, 3f32), (0., 6.), (0., 9.), (0., 12.), (2., 3.), (-3., 2.), (6., 6.), (4., -5.), (0., -4.)] {
            f.home();
            // GTA axes: he looks along -Y. As in the game: his blows go for the nearest one.
            let someone = fight::Someone { id: 1, middle: Vec3::new(x, -y, 0.9), half: if car { 0.7 } else { 0.9 }, radius: if car { 1. } else { 0.35 }, ahead: Vec3::X * if car { 1.4 } else { 0. }, solid: car, near: true };
            f.targets = someone.targets(Vec3::ZERO, fists).collect();
            f.focus[1] = Some(tf_host::space::to_tf(someone.middle));
            let mut first = 0;
            for k in 0..60 { f.step(if k % 12 < 6 { button::ATTACK } else { 0 }); if first == 0 && !f.hits.is_empty() { first = k } }
            let gap = f.trace.iter().map(|(p, _)| f.targets.iter().map(|t| (Vec3::from(t.position) - p).with_y(0.).length() - t.radius).fold(9., f32::min)).fold(9., f32::min);
            ok(format!("blows at {} {x} {y}: {} hits, the first after {:.2} s, no closer than {gap:.2} m", if car { "a car" } else { "someone" }, f.hits.len(), first as f32 / 30.), !f.hits.is_empty());
        } },
        "grab" => for (kind, name, x) in [(1, "a block", 0f32), (2, "a pole", 0.), (3, "something small", 1.5)] {
            f.home();
            // Library axes: he looks along +Z. Offered as the game does it, until he has it.
            f.l.set_offer(Some((kind, 77, [x, 0.5, 3.5], 1.5))).unwrap();
            f.aim = Some(Vec3::new(60., 3., 0.));
            f.run(3, 0);
            let (mut took, mut there, mut last) = (0, 0, String::new());
            let grip = |f: &F| f.l.load_held().unwrap().and_then(|(id, g)| { assert_eq!(id, 77); g }).map(|m| glam::Mat4::from_cols_array(&m));
            for k in 1..90 {
                let s = f.step(if k < 4 { button::GRAB } else { 0 });
                if took == 0 && f.l.load_held().unwrap().is_some() { took = k; f.l.set_offer(None).unwrap(); }
                if there == 0 && s.flags & flag::HOLDING != 0 { there = k }
                last = text(&s.phase);
                if k % 6 == 0 && let Some(m) = grip(&f) { let (_, r, p) = m.to_scale_rotation_translation(); println!("    {k} {last}: hands at {p:.2}, x {:.2} y {:.2} z {:.2}", r * Vec3::X, r * Vec3::Y, r * Vec3::Z) }
            }
            ok(format!("he takes {name}: in his hands after {:.2} s, up after {:.2} s, then {last}", took as f32 / 30., there as f32 / 30.), took > 0 && there > took && last == "robot" && grip(&f).is_some());
            // He walks with it, and neither jumps nor shoots.
            let mut phases = BTreeSet::new();
            for k in 0..40 { phases.insert(text(&f.step(if k < 4 { button::JUMP } else { button::R2 }).phase)); }
            ok(format!("with it he does not jump or shoot: {phases:?}, {} shots", f.shots.len()), phases.len() == 1 && f.shots.is_empty() && grip(&f).is_some());
            let (mut out, mut k, turn) = (vec![], 0, f.l.state().unwrap().rotation);
            while out.is_empty() && k < 90 { f.step(if k < 4 { button::GRAB } else { 0 }); k += 1; out = f.l.take_released().unwrap(); }
            let now = f.l.state().unwrap().rotation;
            let h = |r: [f32; 4]| tf_host::space::heading_of(glam::Quat::from_array(r)).to_degrees();
            ok(format!("thrown {:.2} s after the button: {out:?}, turned from {:.0} to {:.0} degrees", k as f32 / 30., h(turn), h(now)), out == [(77, true)] && f.l.load_held().unwrap().is_none());
            f.run(60, 0);
            // Again: put down with the change button, and lost when he is hit.
            for (how, thrown) in [("the change button", 0), ("a blast", 1), ("it is gone", 2)] {
                f.l.set_offer(Some((kind, 78, [0., 0.5, 3.5], 1.5))).unwrap();
                f.l.teleport([0., 0.05, 0.], 0.).unwrap();
                f.run(3, 0); f.run(4, button::GRAB); f.run(70, 0);
                let had = f.l.load_held().unwrap().is_some();
                f.l.set_offer(None).unwrap();
                match thrown { 1 => f.l.damage_player("IMPACT_EXPLOSION_MED", [0., 1., 5.]).unwrap(), 2 => f.l.lose_load().unwrap(), _ => {} }
                let mut out = vec![];
                for k in 0..120 { f.step(if k < 4 && thrown == 0 { button::TRANSFORM } else { 0 }); out.extend(f.l.take_released().unwrap()); }
                let s = f.l.state().unwrap();
                ok(format!("{name}, {how}: had it {had}, {out:?}, then {} holding {}", text(&s.phase), s.flags & flag::HOLDING != 0), had && out == [(78, false)] && s.flags & flag::HOLDING == 0 && text(&s.phase) == "robot");
                f.l.heal(5000.).unwrap();
            }
        },
        // With a post in his hands the strike button swings it.
        "swing" => for (half, away) in [1.5f32, 3., 4.5].into_iter().flat_map(|h| [5f32, 8., 11.].map(|a| (h, a))) {
            f.home();
            f.l.set_offer(Some((2, 77, [0., 0.5, 3.5], half))).unwrap();
            f.run(3, 0); f.run(4, button::GRAB); f.run(70, 0);
            f.l.set_offer(None).unwrap();
            let someone = fight::Someone { id: 1, middle: Vec3::new(0., -away, 0.9), half: 0.9, radius: 0.35, ahead: Vec3::ZERO, solid: false, near: true };
            f.targets = someone.targets(Vec3::ZERO, fists).collect();
            f.focus[1] = Some(tf_host::space::to_tf(someone.middle));
            f.hits.clear();
            let mut phases = BTreeSet::new();
            for k in 0..120 { phases.insert(text(&f.step(if k % 30 < 4 { button::ATTACK } else { 0 }).phase)); }
            let out = f.l.take_released().unwrap();
            ok(format!("a post of {:.0} m, someone {away} m away: {} hits, damage {:?}, {phases:?}, let go {out:?}", half * 2., f.hits.len(), f.hits.iter().map(|h| h.damage).collect::<Vec<_>>()), !f.hits.is_empty() && out.is_empty());
            f.run(6, button::TRANSFORM); f.run(60, 0);
            f.l.take_released().unwrap();
        },
        // Broadside and end on, from close by and at full speed. He stops, or a tall one runs over its roof; he is never in it.
        "bump" => for (how, ahead, far) in [("broadside", Vec3::X, 9f32), ("broadside", Vec3::X, 30.), ("end on", Vec3::Y, 12.), ("end on", Vec3::Y, 30.)] {
            f.home(); f.trace.clear();
            let car = fight::Someone { id: 1, middle: Vec3::new(0., -far, 0.7), half: 0.7, radius: 1., ahead: ahead * 1.4, solid: true, near: false };
            f.targets = car.targets(Vec3::ZERO, fists).collect();
            f.l.set_camera(Some(&Camera { position: [0., 5., -10.], rotation: glam::Quat::from_rotation_y(std::f32::consts::PI).to_array(), fov: 0.9 })).unwrap();
            for _ in 0..90 {
                f.l.set_targets(&f.targets).unwrap(); f.l.set_input(&Input { left: [0., 1.], ..Default::default() }).unwrap(); f.l.advance(1. / 30.).unwrap();
                let p = Vec3::from(f.l.state().unwrap().position); f.trace.push((p, 0.));
            }
            let gap = f.trace.iter().map(|(p, _)| f.targets.iter().map(|t| (Vec3::from(t.position) - p).with_y(0.).length() - t.radius).fold(99., f32::min)).fold(99., f32::min);
            // How far his feet are under its roof (1.4 m) while he is over it.
            let deep = f.trace.iter().filter(|(p, _)| f.targets.iter().any(|t| (Vec3::from(t.position) - *p).with_y(0.).length() < t.radius)).map(|(p, _)| 1.4 - p.y).fold(f32::MIN, f32::max);
            let (end, up) = (f.trace.last().unwrap().0, f.trace.iter().map(|t| t.0.y).fold(0f32, f32::max));
            ok(format!("he runs into a car {far} m away, {how}: no closer than {gap:.2} m to its side, up to {up:.1} m high{}, ends at {end:.1?}", if deep > f32::MIN { format!(", over it with his feet {:.2} m above its roof at least", -deep) } else { String::new() }), if deep > f32::MIN { deep < 0.2 } else { gap > 0.3 && gap < 3. && end.z < far });
        },
        "shots" => for (name, b, slot, how) in [("fire 1", button::R2, 0, 0), ("fire 1", button::R2, 0, 1), ("fire 1", button::R2, 0, 2), ("fire 2", button::R1, 1, 0), ("fire 2", button::R1, 1, 1), ("fire 2", button::R1, 1, 2)].into_iter().filter(|s| a.get(5).is_none_or(|p| p.parse() == Ok(s.2))) {
            // At a wall, at a car, at a car he keeps his aim on.
            println!("-- {name} at {}", ["a wall", "a car", "a car he is locked on"][how]);
            for at in [Vec3::new(0., 0.9, 4.), Vec3::new(1., 0.9, 25.), Vec3::new(-10., 12., 60.), Vec3::new(12., 1., -8.)] {
                f.home();
                f.aim = Some(at); f.solid = how == 0;
                if how > 0 { f.targets = fight::Someone { id: 1, middle: tf_host::space::to_gta(at), half: 0.7, radius: 1., ahead: Vec3::X * 1.4, solid: true, near: false }.targets(Vec3::ZERO, fists).collect(); }
                if how > 1 { f.focus[0] = Some(at); }
                let start = f.t; let mut first = 0;
                for _ in 0..90 { f.step(b); if first == 0 && !f.shots.is_empty() { first = f.t - start } }
                // How far the line of a shot passes the point aimed at.
                let off = f.shots.iter().map(|s| { let (m, d) = (Vec3::from(s.muzzle), Vec3::from(s.direction)); (at - m).cross(d).length() }).fold(0f32, f32::max);
                let s = f.shots.first().copied().unwrap_or_default();
                f.run(170, 0);
                if std::env::var_os("TF_TRACE").is_some() { println!("    {:?}", f.blasts.iter().map(|(t, b)| (t - start, b.slot, b.at.map(|x| x.round()))).collect::<Vec<_>>()); }
                let gone: Vec<_> = f.blasts.iter().filter(|(_, b)| b.slot == slot).collect();
                let miss = gone.iter().map(|(_, b)| Vec3::from(b.at).distance(at)).fold(0f32, f32::max);
                let close = gone.iter().filter(|(_, b)| Vec3::from(b.at).distance(at) < b.radius + 1.).count();
                let flight = gone.first().map_or(0., |(t, _)| (t - start - first) as f32 / 30.);
                ok(format!("   {} of {} went off, {close} within their radius of it, radius {:?}, worst {miss:.1} m from the crosshair, first after {flight:.2} s", gone.len(), f.shots.len(), gone.first().map(|(_, b)| b.radius)), (at.length() > 50. && !gone.is_empty() || gone.len() + 1 >= f.shots.len()) && (how == 0 && miss < 3. + 0.25 * at.length() || how == 1 || close * 4 >= gone.len()));
                ok(format!("{name} at {at:.0}: {} shots in 3 s, the first after {:.2} s, {} slot {}, from {:.1?}, worst {off:.2} m off", f.shots.len(), first as f32 / 30., text(&s.weapon), s.slot, s.muzzle), !f.shots.is_empty() && off < 0.5);
            }
        },
        // A lasting fight: hits of one kind every so many ticks. He has to take them, and must be able to get up.
        "siege" => for (kind, every, first) in [(0usize, 3u32, None), (1, 9, None), (2, 45, None), (3, 45, None), (0, 3, Some(3usize)), (1, 9, Some(3)), (3, 20, None)] {
            f.home();
            if let Some(k) = first { f.l.damage_player(fight::IMPACTS[k], [0., 3., 8.]).unwrap(); }
            let (mut seen, mut up, mut last) = (vec![], 0, f.l.state().unwrap());
            let mut dead = None;
            for k in 0..900u32 {
                if k % every == 0 { let p = last.position; f.l.damage_player(fight::IMPACTS[kind], [p[0], p[1] + 2., p[2] + 8.]).unwrap(); }
                last = f.step(0);
                let p = text(&last.phase);
                up += u32::from(p == "robot");
                if seen.last().is_none_or(|(_, q)| *q != p) { seen.push((k as f32 / 30., p)) }
                if last.flags & flag::DEAD != 0 { dead = Some(k as f32 / 30.); break }
            }
            seen.truncate(12);
            println!("  {} every {:.1} s, first {first:?}: on his feet {:.0} s, health {}, dead {dead:?}, {seen:?}", fight::IMPACTS[kind], every as f32 / 30., up as f32 / 30., last.health);
            f.l.change_character(&a[2]).unwrap(); f.run(30, 0);
        },
        // As the plugin does it under fire that never ends: a throw every 5 s, plain hits between.
        "end" => {
            f.home();
            let (mut thrown, mut down, mut last) = (-99., 0, f.l.state().unwrap());
            for k in 0..1800u32 {
                let t = k as f32 / 30.;
                if k % 10 == 0 {
                    let throw = t - thrown > 5. && last.health > last.max_health * 0.02;
                    if throw { thrown = t }
                    for _ in 0..if throw { 1 } else { 6 } { let p = last.position; f.l.damage_player(fight::IMPACTS[if throw { 3 } else { 1 }], [p[0], p[1] + 2., p[2] + 8.]).unwrap(); }
                }
                last = f.step(0);
                if k % 45 == 0 { println!("  {t:5.1} s: health {}, {}, flags {:x}", last.health, text(&last.phase), last.flags) }
                if last.flags & flag::DEAD != 0 { down = k; break }
            }
            ok(format!("under fire without end he falls after {:.1} s, {}", down as f32 / 30., text(&last.phase)), down > 0);
        },
        _ => {
            for car in [false, true] {
                f.home();
                if car { f.run(3, button::TRANSFORM); f.run(75, 0); }
                println!("== as {}", text(&f.l.state().unwrap().phase));
                for i in fight::IMPACTS {
                    let before = f.l.state().unwrap();
                    f.l.damage_player(i, [0., 3., 8.]).unwrap();
                    let mut phases = vec![]; let mut s = before;
                    for _ in 0..75 { s = f.step(0); let p = text(&s.phase); if phases.last() != Some(&p) { phases.push(p) } }
                    ok(format!("{i}: health {} -> {}, {phases:?}, moved {:.1} m", before.health, s.health, Vec3::from(s.position).distance(before.position.into())), s.health < before.health);
                }
                let before = f.l.state().unwrap().health;
                f.l.heal(100.).unwrap(); f.run(2, 0);
                ok(format!("repair: {before} -> {}", f.l.state().unwrap().health), f.l.state().unwrap().health > before);
                let mut n = 0;
                while f.l.state().unwrap().flags & flag::DEAD == 0 && n < 400 { f.l.damage_player(fight::IMPACTS[if n % 6 == 0 { 3 } else { 1 }], [0., 3., 8.]).unwrap(); f.run(10, 0); n += 1 }
                let mut seen = vec![]; for k in 0..150 { let s = f.step(0); let p = text(&s.phase); if seen.last().is_none_or(|(_, q)| *q != p) { seen.push((k as f32 / 30., p)) } }
                ok(format!("destroyed after {n}: {seen:?}"), n < 400);
                f.l.change_character(&a[2]).unwrap(); f.run(30, 0);
            }
        }
    }
    println!("{} parts not in the pack\n{bad} failures", f.unknown.len());
    bad
}
