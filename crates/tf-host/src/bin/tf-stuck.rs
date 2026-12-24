//! `tf-stuck <dll> <cache dir> <map> <character> [first seed] [seeds]`: he runs, jumps and shoots at random among GTA's rocks and
//! trees. He may not stay in the air while something holds him up, nor roll on and on.
use glam::Vec3;
use tf_host::abi::*;
use tf_host::{space, world::World};

const PLACES: [(&str, [f32; 2]); 8] = [
    ("Paleto forest", [-600., 5500.]), ("Raton Canyon", [-1500., 4400.]), ("Mount Chiliad", [450., 5570.]), ("Vinewood hills", [500., 1500.]),
    ("Tongva hills", [-1900., 1900.]), ("desert rocks", [2400., 2700.]), ("Tataviam mountains", [2300., 1000.]), ("Zancudo woods", [-1600., 2500.]),
];
fn main() {
    // The library stays on a thread that never ends, as in the game.
    let (done, end) = std::sync::mpsc::channel();
    std::thread::Builder::new().stack_size(16 << 20).spawn(move || { let bad = all(); done.send(bad).unwrap(); loop { std::thread::park() } }).unwrap();
    std::process::exit(end.recv().map_or(2, |bad| i32::from(bad > 0)));
}
fn all() -> i32 {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let n = |k: usize, or: u32| a.get(k).map_or(or, |s| s.parse().unwrap());
    let l = Library::load(a[0].as_ref()).unwrap();
    l.open_game(None, &a[1]).unwrap();
    l.open(&a[3], [0., 0.05, 0.], 0., false).unwrap();
    let mut world = World::open(a[2].as_ref()).unwrap();
    let mut bad = 0;
    for seed in n(4, 0)..n(4, 0) + n(5, 8) {
        let (name, [x, y]) = PLACES[seed as usize % PLACES.len()];
        let mut r = u64::from(seed) * 0x9e37_79b9_7f4a_7c15 + 1;
        let mut next = |n: u32| { r ^= r << 13; r ^= r >> 7; r ^= r << 17; (r >> 20) as u32 % n };
        let centre = Vec3::new(x + next(120) as f32 - 60., y + next(120) as f32 - 60., 0.);
        // The ground is somewhere between the sea and the top of Mount Chiliad.
        let Some((patch, z)) = (0..6).rev().find_map(|k| { let p = world.patch(centre + Vec3::Z * (k as f32 * 150. + 60.), 110., 60.); let z = p.ground(centre + Vec3::Z * 1000., 2000.)?; Some((p, z)) }) else { println!("no ground at {name}"); continue };
        let origin = centre.with_z(z);
        let faces = world.triangles(&patch, origin);
        l.set_world(&faces).unwrap();
        l.teleport([0., 0.5, 0.], 0.).unwrap();
        eprintln!("== seed {seed} {name} {origin:.0}, {} triangles", faces.len());
        let (mut buttons, mut left, mut angle, mut stay) = (0, [0f32; 2], 0f32, 0);
        let mut tap = 0;
        let (mut low, mut lowest) = (0u32, 0u32);
        let (mut trace, mut held, mut worst): (Vec<(Vec3, String, u32)>, u32, u32) = (vec![], 0, 0);
        for t in 0..30 * 60 {
            if stay == 0 {
                stay = 5 + next(40);
                angle += next(200) as f32 / 100. - 1.;
                left = match next(5) { 0 => [0., 0.], 1 => [next(200) as f32 / 100. - 1., next(200) as f32 / 100. - 1.], _ => [0., 1.] };
                buttons = [0, button::R2, button::R1, button::R2 | button::R1, button::R2, button::R1][next(6) as usize];
                if next(3) == 0 { buttons |= button::JUMP }
            }
            stay -= 1;
            // Taps of a movement key: twice within 0.3 s is a dodge roll.
            if tap > 0 { tap -= 1 } else if next(25) == 0 { tap = 12 }
            let left = if tap > 0 && tap / 3 % 2 == 1 { [0.; 2] } else { left };
            // A tap, not held.
            if stay % 12 == 0 { buttons &= !button::JUMP }
            let forward = Vec3::new(angle.sin(), -0.1, angle.cos());
            let p = trace.last().map_or(Vec3::ZERO, |t| t.0);
            // Back to the middle before the ground ends.
            if p.with_y(0.).length() > 80. || p.y < -80. { l.teleport([0., 0.5, 0.], 0.).unwrap() }
            l.set_camera(Some(&Camera { position: (p + Vec3::Y * 4. - forward * 9.).to_array(), rotation: glam::Quat::from_rotation_arc(Vec3::NEG_Z, forward.normalize()).to_array(), fov: 0.9 })).unwrap();
            l.set_aim(Some((p + forward * 60.).to_array()), true).unwrap();
            l.set_input(&Input { buttons, left, ..Default::default() }).unwrap();
            l.advance(1. / 30.).unwrap();
            let s = l.state().unwrap();
            let (at, phase) = (Vec3::from(s.position), text(&s.phase));
            eprintln!("{seed} {t} b{buttons:x} l{:.1},{:.1} {phase} n{} at {at:.2} v {:.2}", left[0], left[1], s.native_state, Vec3::from(s.velocity));
            trace.push((at, phase, s.native_state));
            let gap = { let g = space::to_gta(at) + origin; patch.ground(g + Vec3::Z * 0.7, 40.).map_or(40., |z| g.z - z) };
            low = if gap < 0.7 && matches!(trace[trace.len() - 1].1.as_str(), "jump" | "fall") { low + 1 } else { 0 };
            if low == 30 { println!("  seed {seed} {name}: at {:.1} s a second in the air {gap:.1} m over the ground at {:.1}, {:.1} m in it", t as f32 / 30., space::to_gta(at) + origin, trace[trace.len() - 30].0.distance(at)) }
            lowest = lowest.max(low);
            // In the air for a second, and yet no higher or lower.
            let last = &trace[trace.len().saturating_sub(30)..];
            let still = last.len() == 30 && last.iter().all(|t| matches!(t.1.as_str(), "jump" | "fall") && (t.0.y - at.y).abs() < 0.4);
            held = if still { held + 1 } else { 0 };
            worst = worst.max(held);
            if held == 1 { println!("  seed {seed} {name}: at {:.1} s he hangs at {:.1} ({} {})", t as f32 / 30., space::to_gta(at) + origin, last[29].1, last[29].2) }
        }
        println!("{} seed {seed} {name}: hung for {:.1} s at most, {:.1} s in the air close to the ground", if worst > 0 { "FAIL" } else { "ok  " }, if worst > 0 { 1. + worst as f32 / 30. } else { 0. }, lowest as f32 / 30.);
        bad += i32::from(worst > 0);
    }
    bad
}
