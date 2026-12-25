//! `tf-poses <dll> <cache dir> <character> <out.json> [film.json]`: where every part stands as a robot, at both ends of a change of form, and as a car.
//! `height`: how high above that ground the place is that the library reports for him, at each of them.
//! `film.json`: the same at every step of both changes, to look at.
//! For tools/part-pack: parts that lie on each other at those moments are the same piece. GTA axes, from the ground under him, facing +Y.
use glam::{Mat4, Quat};
use serde_json::json;
use tf_host::abi::{Draw, Input, Library, Triangle, button, terrain, text};
use tf_host::{parts, space};

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    let [_, dll, cache, character, out, film @ ..] = args.as_slice() else { return Err("tf-poses <dll> <cache dir> <character> <out.json> [film.json]".into()) };
    let run = |e: tf_host::abi::Error| e.to_string();
    let lib = Library::load(dll.as_ref()).map_err(run)?;
    lib.open_game(None, cache).map_err(run)?;
    lib.open(character, [0.; 3], 0., false).map_err(run)?;
    let s = 900.;
    let ground = [[[-s, 0., -s], [-s, 0., s], [s, 0., s]], [[-s, 0., -s], [s, 0., s], [s, 0., -s]]];
    lib.set_world(&ground.map(|vertices| Triangle { vertices, class: terrain::TARMAC })).map_err(run)?;
    let (mut draws, mut matrices): (Vec<Draw>, Vec<[f32; 16]>) = (vec![], vec![]);
    let height = || lib.state().map(|s| json!(space::to_gta(s.position.into()).z)).map_err(run);
    let mut heights = serde_json::Map::new();
    let mut look = || -> Result<serde_json::Value, String> {
        lib.draws(&mut draws, &mut matrices).map_err(run)?;
        let st = lib.state().map_err(run)?;
        let back = Quat::from_rotation_z(-space::heading_to_gta(space::heading_of(Quat::from_array(st.rotation))).to_radians());
        let at = space::to_gta(st.position.into()).with_z(0.);
        let mut list = vec![];
        for d in draws.iter().filter(|d| parts::is_part(d)) {
            let (v, i) = lib.mesh(d.mesh).map_err(run)?;
            let m = |j: usize| Mat4::from_cols_array(&matrices[d.first_matrix as usize + j]);
            let mirrored = parts::mirrors(&m(0));
            for p in parts::split(d, &v, &i, mirrored) {
                if p.joint >= d.matrix_count as usize { continue }
                let Some(pose) = parts::pose(&m(p.joint), mirrored, p.centre) else { continue };
                list.push(json!({"name": p.name, "position": (back * (pose.position - at)).to_array(), "rotation": (back * pose.rotation).to_array()}));
            }
        }
        Ok(json!(list))
    };
    let step = |seconds: f32, buttons: u32, sleep: bool| -> Result<(), String> {
        lib.set_input(&Input { buttons, left: [0.; 2], right: [0.; 2] }).map_err(run)?;
        for _ in 0..(seconds * 60.) as usize {
            if sleep { std::thread::sleep(std::time::Duration::from_millis(12)) }
            lib.advance(1. / 60.).map_err(run)?;
        }
        Ok(())
    };
    let mut poses = serde_json::Map::new();
    let mut frames = vec![];
    step(2., 0, false)?;
    poses.insert("robot".into(), look()?);
    for (first, last, rest) in [("leaves_robot", "becomes_car", "car"), ("leaves_car", "becomes_robot", "robot_again")] {
        // Tick by tick: the first and the last moment between the two forms.
        let (mut seen, mut before, mut high) = (false, serde_json::Value::Null, serde_json::Value::Null);
        for k in 0..240 {
            step(1. / 60. + 1e-4, if k < 6 { button::TRANSFORM } else { 0 }, true)?;
            // Only the model made for changing counts: it is both forms in one.
            let changing = text(&lib.state().map_err(run)?.model).ends_with("Tran");
            if changing {
                (before, high) = (look()?, height()?);
                if !seen { poses.insert(first.into(), before.clone()); }
                seen = true;
                if !film.is_empty() { frames.push(json!([first, k, before])) }
            } else if seen { break }
        }
        if !seen { return Err(format!("{first}: he did not change")) }
        poses.insert(last.into(), before);
        heights.insert(last.into(), high);
        // Wheels and lamps come from a thread of the library, in real time.
        step(if rest == "car" { 6. } else { 3. }, 0, true)?;
        poses.insert(rest.into(), look()?);
        heights.insert(rest.into(), height()?);
    }
    if let Some(f) = film.first() { std::fs::write(f, serde_json::to_vec(&frames).unwrap()).map_err(|e| e.to_string())? }
    poses.insert("height".into(), json!(heights));
    lib.close().map_err(run)?;
    for (n, l) in &poses { println!("{n}: {}", l.as_array().map_or(l.to_string(), |l| format!("{} parts", l.len()))) }
    std::fs::write(out, serde_json::to_vec(&poses).unwrap()).map_err(|e| e.to_string())
}
