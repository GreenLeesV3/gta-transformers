//! `tf-export <dll> <cache dir> <character> <out dir>`: plays a character through his moves and writes every solid
//! mesh and its textures, for tools/part-pack. Made from your own copy; the output stays on your PC.
use glam::Mat4;
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;
use tf_host::abi::{Input, Library, Triangle, button as b, terrain, text};
use tf_host::{effects, fight, parts};

/// Wheels and lamps are read in the background: this long in the car form, in real time.
const WAIT: f32 = 9.;

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    let [_, dll, cache, character, out] = args.as_slice() else { return Err("tf-export <dll> <cache dir> <character> <out dir>".into()) };
    let run = |e: tf_host::abi::Error| e.to_string();
    let lib = Library::load(dll.as_ref()).map_err(run)?;
    lib.open_game(None, cache).map_err(run)?;
    lib.open(character, [0.; 3], 0., false).map_err(run)?;
    let result = export(&lib, character, out.as_ref());
    lib.close().map_err(run)?;
    result
}

fn export(lib: &Library, character: &str, out: &Path) -> Result<(), String> {
    let run = |e: tf_host::abi::Error| e.to_string();
    let io = |e: std::io::Error| e.to_string();
    std::fs::create_dir_all(out).map_err(io)?;
    let s = 900.;
    // Ground, and a wall to climb.
    let quad = |a: [f32; 3], b: [f32; 3], c: [f32; 3], d: [f32; 3], class| [Triangle { vertices: [a, b, c], class }, Triangle { vertices: [a, c, d], class }];
    let mut world = quad([-s, 0., -s], [-s, 0., s], [s, 0., s], [s, 0., -s], terrain::TARMAC).to_vec();
    world.extend(quad([-40., 0., 30.], [-40., 60., 30.], [40., 60., 30.], [40., 0., 30.], terrain::BUILDING));
    lib.set_world(&world).map_err(run)?;
    let still = [0., 0.];
    let mut steps: Vec<(f32, u32, [f32; 2])> = vec![(0.5, 0, still), (1.5, 0, [0., -1.]), (0.3, 0, still)];
    for _ in 0..5 {
        steps.extend([(0.1, b::ATTACK, still), (0.3, 0, still)]);
    }
    steps.extend([(1., b::R2, still), (1., b::R1, still), (0.8, b::L2, still), (0.5, b::GRAB, still), (0.4, 0, still)]);
    steps.extend([(0.3, b::JUMP, still), (0.2, 0, still), (0.3, b::JUMP, still), (2., 0, still), (0.2, b::JUMP | b::ATTACK, still), (1.5, 0, still)]);
    steps.extend([(0.1, b::TRANSFORM, still), (2.5, 0, still), (WAIT, 0, still), (2.5, b::JUMP, [0.5, 0.]), (1., b::JUMP | b::L1, still), (1., b::R2, still), (1., b::R1, still), (1., b::ATTACK, still)]);
    steps.extend([(0.1, b::TRANSFORM, still), (3., 0, still), (1., b::JUMP | b::R2, still), (1.5, 0, still)]);
    // Fired at, and struck at, someone: the impacts.
    for button in [b::R2, b::R1, b::ATTACK, b::L1 | b::R2] { steps.extend([(1.6, button, still), (1., 0, still)]); }
    let from = steps.len() - 8;

    let (mut draws, mut matrices) = (vec![], vec![]);
    let mut names: HashMap<(u32, bool), Vec<(usize, String)>> = HashMap::new();
    let mut written = BTreeMap::<String, serde_json::Value>::new();
    let mut textures = BTreeMap::<u32, String>::new();
    let mut texture_list = BTreeMap::<String, serde_json::Value>::new();
    // How many objects of each model are needed at once, in each of the three model sets.
    let mut most = BTreeMap::<String, usize>::new();
    let mut busiest = BTreeMap::<String, usize>::new();
    let mut left_out = BTreeSet::new();
    let mut pictures = BTreeMap::<(u32, bool), String>::new();
    let mut effect_list = BTreeMap::<String, serde_json::Value>::new();
    for (n, (seconds, buttons, left)) in steps.into_iter().enumerate() {
        if n >= from {
            let s = lib.state().map_err(run)?;
            let ahead = glam::Quat::from_array(s.rotation) * glam::Vec3::Z * if buttons & b::ATTACK != 0 { 3. } else { 15. } + glam::Vec3::from(s.position);
            let someone = fight::Someone { id: 1, middle: tf_host::space::to_gta(ahead) + glam::Vec3::Z, half: 1., radius: 1., ahead: glam::Vec3::ZERO, solid: true, near: true };
            lib.set_targets(&someone.targets(glam::Vec3::ZERO, tf_host::body::Body::of(character).fists).collect::<Vec<_>>()).map_err(run)?;
            lib.set_aim(Some((ahead + glam::Vec3::Y).to_array()), true).map_err(run)?;
        }
        lib.set_input(&Input { buttons, left, right: still }).map_err(run)?;
        for _ in 0..(seconds * 60.) as usize {
            if seconds == WAIT { std::thread::sleep(std::time::Duration::from_millis(16)) }
            lib.advance(1. / 60.).map_err(run)?;
            lib.draws(&mut draws, &mut matrices).map_err(run)?;
            let mut now = HashMap::<String, usize>::new();
            for d in &draws {
                if !parts::is_part(d) {
                    let glows = effects::glows(d);
                    if effects::is_effect(d) && !pictures.contains_key(&(d.textures[0], glows)) {
                        let (info, bytes) = lib.texture(d.textures[0]).map_err(run)?;
                        let name = effects::name(&bytes);
                        std::fs::write(out.join(format!("{name}.bin")), &bytes).map_err(io)?;
                        let name = name + if glows { "a" } else { "" };
                        effect_list.insert(name.clone(), json!({"width": info.width, "height": info.height, "mips": info.mips, "format": info.dxgi_format}));
                        pictures.insert((d.textures[0], glows), name);
                    }
                    continue;
                }
                let m = |j: usize| Mat4::from_cols_array(&matrices[d.first_matrix as usize + j]);
                if (0..d.matrix_count as usize).all(|j| parts::hidden(&m(j))) { continue }
                let mirrored = parts::mirrors(&m(0));
                if !names.contains_key(&(d.mesh, mirrored)) {
                    let (v, i) = lib.mesh(d.mesh).map_err(run)?;
                    let mut list = vec![];
                    for p in parts::split(d, &v, &i, mirrored) {
                        let mut maps = [0usize; 4].map(|_| String::new());
                        for (k, slot) in [0, 2, 3, 4].into_iter().enumerate() {
                            let id = d.textures[slot];
                            if id == 0 { continue }
                            if !textures.contains_key(&id) {
                                let (info, bytes) = lib.texture(id).map_err(run)?;
                                let name = format!("tft_{:016x}", bytes.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ *b as u64).wrapping_mul(0x100_0000_01b3)));
                                std::fs::write(out.join(format!("{name}.bin")), &bytes).map_err(io)?;
                                texture_list.insert(name.clone(), json!({"width": info.width, "height": info.height, "layers": info.layers, "mips": info.mips, "format": info.dxgi_format, "slot": slot}));
                                textures.insert(id, name);
                            }
                            maps[k] = textures[&id].clone();
                        }
                        let flat = |v: &[glam::Vec3]| v.iter().flat_map(|v| v.to_array()).collect::<Vec<_>>();
                        written.entry(p.name.clone()).or_insert_with(|| {
                            json!({
                                "name": p.name, "base": maps[0], "specular": maps[1], "normal": maps[2], "cube": maps[3],
                                "blend": d.blend, "cull": d.cull, "mirrored": mirrored, "model": lib.state().map(|s| text(&s.model)).unwrap_or_default(),
                                "params": d.params[..9].to_vec(),
                                "positions": flat(&p.positions), "normals": flat(&p.normals), "tangents": p.tangents.concat(), "uvs": p.uvs.concat(), "indices": p.indices,
                            })
                        });
                        list.push((p.joint, p.name));
                    }
                    names.insert((d.mesh, mirrored), list);
                }
                for (joint, name) in &names[&(d.mesh, mirrored)] {
                    if *joint >= d.matrix_count as usize { left_out.insert(name.clone()); }
                    *now.entry(name.clone()).or_default() += 1;
                }
            }
            let total: usize = now.values().sum();
            let model = text(&lib.state().map_err(run)?.model);
            let top = busiest.entry(model).or_default();
            *top = total.max(*top);
            for (n, c) in now {
                let m = most.entry(n).or_default();
                *m = c.max(*m);
            }
        }
    }
    let triangles: usize = written.values().map(|p| p["indices"].as_array().unwrap().len() / 3).sum();
    let mirrored = written.values().filter(|p| p["mirrored"] == true).count();
    println!("{character}: {} models ({mirrored} mirrored), {triangles} triangles, {} textures; objects needed {}; most at once {busiest:?}", written.len(), texture_list.len(), most.values().sum::<usize>());
    println!("effect textures: {effect_list:?}; without a matrix: {left_out:?}");
    for (n, t) in &texture_list { println!("  {n} {t}"); }
    let list: Vec<_> = written.into_iter().map(|(n, mut p)| { p["count"] = json!(most[&n]); p }).collect();
    let doc = json!({"character": character, "textures": texture_list, "effects": effect_list, "parts": list});
    std::fs::write(out.join("parts.json"), serde_json::to_vec(&doc).unwrap()).map_err(io)
}
