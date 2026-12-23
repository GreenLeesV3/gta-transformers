//! `tf-view <dll> <cache dir> <character> <export dir> <out dir>`: small pictures of the character built from his
//! exported parts, placed exactly as the game objects will be. What is wrong here will be wrong in the game.
use glam::{Mat4, Vec3};
use std::collections::HashMap;
use std::path::Path;
use tf_host::abi::{Input, Library, Triangle, button, terrain, text};
use tf_host::{parts, space};

struct Model { positions: Vec<Vec3>, uvs: Vec<[f32; 2]>, indices: Vec<usize>, base: String }
struct Image { w: usize, h: usize, rgb: Vec<[u8; 3]> }
const SIZE: usize = 640;

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    let [_, dll, cache, character, export, out] = args.as_slice() else { return Err("tf-view <dll> <cache dir> <character> <export dir> <out dir>".into()) };
    let run = |e: tf_host::abi::Error| e.to_string();
    let (models, images) = load(export.as_ref())?;
    std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let lib = Library::load(dll.as_ref()).map_err(run)?;
    lib.open_game(None, cache).map_err(run)?;
    lib.open(character, [0.; 3], 0., false).map_err(run)?;
    let s = 900.;
    let ground = [[[-s, 0., -s], [-s, 0., s], [s, 0., s]], [[-s, 0., -s], [s, 0., s], [s, 0., -s]]];
    lib.set_world(&ground.map(|vertices| Triangle { vertices, class: terrain::TARMAC })).map_err(run)?;
    let still = [0., 0.];
    let shots = [("1-stand", 1., 0, still), ("2-run", 1.2, 0, [0., 1.]), ("3-attack", 0.35, button::ATTACK, still), ("4-settle", 2., 0, still), ("5-press", 0.1, button::TRANSFORM, still),
        ("6-change", 0.35, 0, still), ("7-change", 0.3, 0, still), ("8-car", 9., 0, still), ("9-drive", 1.5, button::JUMP, [0.6, 0.])];
    let (mut draws, mut matrices) = (vec![], vec![]);
    for (name, seconds, buttons, left) in shots {
        lib.set_input(&Input { buttons, left, right: still }).map_err(run)?;
        // The library reads some things in the background, so give it real time as a game would.
        for _ in 0..(seconds * 60.) as usize { std::thread::sleep(std::time::Duration::from_millis(12)); lib.advance(1. / 60.).map_err(run)?; }
        lib.draws(&mut draws, &mut matrices).map_err(run)?;
        let st = lib.state().map_err(run)?;
        let at = space::to_gta(st.position.into());
        let eye = at + glam::Quat::from_rotation_z(space::heading_to_gta(space::heading_of(glam::Quat::from_array(st.rotation))).to_radians()) * Vec3::new(5., 8., 4.);
        let view = glam::Mat4::perspective_rh(0.9, 1., 0.1, 100.) * Mat4::look_at_rh(eye, at + Vec3::Z * 2.2, Vec3::Z);
        let (mut rgb, mut depth) = (vec![40u8; SIZE * SIZE * 3], vec![f32::MAX; SIZE * SIZE]);
        let (mut shown, mut hidden, mut unknown, mut odd) = (0, 0, 0, 0);
        for d in draws.iter().filter(|d| parts::is_part(d)) {
            let (v, i) = lib.mesh(d.mesh).map_err(run)?;
            let m = |j: usize| Mat4::from_cols_array(&matrices[d.first_matrix as usize + j]);
            let mirrored = parts::mirrors(&m(0));
            for p in parts::split(d, &v, &i, mirrored) {
                let Some(model) = models.get(&p.name) else { unknown += 1; continue };
                let Some(pose) = parts::pose(&m(p.joint), mirrored, p.centre) else { hidden += 1; continue };
                shown += 1;
                let true_matrix = space::matrix_to_gta(m(p.joint));
                let off = p.positions.iter().map(|v| true_matrix.transform_point3(*v).distance(pose.rotation * *v + pose.position)).fold(0., f32::max);
                if std::env::var_os("TF_VIEW_REST").is_some() && text(&st.model).ends_with("Car") {
                    println!("  part {} mesh {} blend {} cull {} base {} {} t, middle {:.2} size {:.2}, scale {:.2} {:.2} {:.2}", p.name, d.mesh, d.blend, d.cull, model.base, p.indices.len() / 3, pose.rotation * p.centre + pose.position - at, p.radius, m(p.joint).x_axis.length(), m(p.joint).y_axis.length(), m(p.joint).z_axis.length());
                }
                if !mirrored && off > 0.05 { odd += 1 }
                draw(&mut rgb, &mut depth, &view, model, &images[&model.base], |v| pose.rotation * v + pose.position);
            }
        }
        if std::env::var_os("TF_VIEW_REST").is_some() {
            for d in draws.iter().filter(|d| !parts::is_part(d)) {
                let (v, i) = lib.mesh(d.mesh).map_err(run)?;
                let m = Mat4::from_cols_array(&matrices[d.first_matrix as usize]);
                println!("  not a part: mesh {} rev {} blend {} cull {} tex {:?} {} v {} t at {:.2} scale {:.2} opacity {:.2}", d.mesh, d.mesh_revision, d.blend, d.cull, d.textures, v.len(), i.len() / 3, m.w_axis.truncate() - Vec3::from(st.position), m.x_axis.length(), d.params[4][0]);
            }
        }
        println!("{name}: model {} phase {} shown {shown} hidden {hidden} unknown {unknown}, more than 5 cm off because of scale {odd}", text(&st.model), text(&st.phase));
        let mut file = format!("P6 {SIZE} {SIZE} 255\n").into_bytes();
        file.extend(&rgb);
        std::fs::write(Path::new(out).join(format!("{name}.ppm")), file).map_err(|e| e.to_string())?;
    }
    lib.close().map_err(run)
}

fn draw(rgb: &mut [u8], depth: &mut [f32], view: &Mat4, m: &Model, image: &Image, place: impl Fn(Vec3) -> Vec3) {
    for t in m.indices.as_chunks::<3>().0 {
        let w = t.map(|i| place(m.positions[i]));
        let c = w.map(|p| *view * p.extend(1.));
        if c.iter().any(|c| c.w < 0.1) { continue }
        let s = c.map(|c| Vec3::new((c.x / c.w + 1.) * SIZE as f32 / 2., (1. - c.y / c.w) * SIZE as f32 / 2., 1. / c.w));
        let area = (s[1] - s[0]).truncate().perp_dot((s[2] - s[0]).truncate());
        // Counter-clockwise from outside is clockwise on a screen whose y points down.
        if area >= 0. { continue }
        let light = 0.35 + 0.65 * (w[1] - w[0]).cross(w[2] - w[0]).normalize_or(Vec3::Z).dot(Vec3::new(0.3, 0.5, 0.8).normalize()).max(0.);
        let lo = s[0].min(s[1]).min(s[2]);
        let hi = s[0].max(s[1]).max(s[2]);
        for y in lo.y.max(0.) as usize..=(hi.y.max(0.) as usize).min(SIZE - 1) {
            for x in lo.x.max(0.) as usize..=(hi.x.max(0.) as usize).min(SIZE - 1) {
                let p = glam::Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
                let b: [f32; 3] = std::array::from_fn(|k| (s[(k + 2) % 3].truncate() - s[(k + 1) % 3].truncate()).perp_dot(p - s[(k + 1) % 3].truncate()) / area);
                if b.iter().any(|b| *b < 0.) { continue }
                let near: f32 = (0..3).map(|k| b[k] * s[k].z).sum();
                let z = 1. / near;
                if z >= depth[y * SIZE + x] { continue }
                depth[y * SIZE + x] = z;
                let uv = |a: usize| (0..3).map(|k| b[k] * s[k].z * m.uvs[t[k]][a]).sum::<f32>() * z;
                let texel = image.rgb[(uv(1).rem_euclid(1.) * image.h as f32) as usize % image.h * image.w + (uv(0).rem_euclid(1.) * image.w as f32) as usize % image.w];
                for k in 0..3 { rgb[(y * SIZE + x) * 3 + k] = (texel[k] as f32 * light).min(255.) as u8; }
            }
        }
    }
}

fn load(folder: &Path) -> Result<(HashMap<String, Model>, HashMap<String, Image>), String> {
    let doc: serde_json::Value = serde_json::from_slice(&std::fs::read(folder.join("parts.json")).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let floats = |v: &serde_json::Value| v.as_array().unwrap().iter().map(|x| x.as_f64().unwrap() as f32).collect::<Vec<_>>();
    let mut images = HashMap::new();
    let mut models = HashMap::new();
    for p in doc["parts"].as_array().ok_or("no parts")? {
        let base = p["base"].as_str().unwrap().to_string();
        if !images.contains_key(&base) {
            let t = &doc["textures"][&base];
            let n = |k: &str| t[k].as_u64().unwrap() as usize;
            images.insert(base.clone(), colours(n("width"), n("height"), n("format"), &std::fs::read(folder.join(format!("{base}.bin"))).map_err(|e| e.to_string())?));
        }
        models.insert(p["name"].as_str().unwrap().to_string(), Model {
            positions: floats(&p["positions"]).as_chunks::<3>().0.iter().map(|v| Vec3::from(*v)).collect(),
            uvs: floats(&p["uvs"]).as_chunks::<2>().0.to_vec(),
            indices: p["indices"].as_array().unwrap().iter().map(|x| x.as_u64().unwrap() as usize).collect(),
            base,
        });
    }
    Ok((models, images))
}

/// The colour half of a BC1/BC2/BC3 texture's largest level.
fn colours(w: usize, h: usize, format: usize, data: &[u8]) -> Image {
    let (step, skip) = if format < 73 { (8, 0) } else { (16, 8) };
    let mut rgb = vec![[0; 3]; w * h];
    for (n, block) in data.chunks(step).take((w / 4) * (h / 4)).enumerate() {
        let b = &block[skip..];
        let c = [u16::from_le_bytes([b[0], b[1]]), u16::from_le_bytes([b[2], b[3]])];
        let open = |c: u16| [(c >> 11) as f32 * 255. / 31., (c >> 5 & 63) as f32 * 255. / 63., (c & 31) as f32 * 255. / 31.];
        let (p, q) = (open(c[0]), open(c[1]));
        let bits = u32::from_le_bytes([b[4], b[5], b[6], b[7]]);
        for i in 0..16 {
            let four = c[0] > c[1] || step == 16;
            let mix = match (bits >> (2 * i) & 3, four) { (0, _) => 1., (1, _) => 0., (2, true) => 2. / 3., (3, true) => 1. / 3., (2, false) => 0.5, _ => 0. };
            rgb[(n / (w / 4) * 4 + i / 4) * w + n % (w / 4) * 4 + i % 4] = std::array::from_fn(|k| (p[k] * mix + q[k] * (1. - mix)) as u8);
        }
    }
    Image { w, h, rgb }
}
