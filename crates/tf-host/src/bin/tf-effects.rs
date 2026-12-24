//! `tf-effects <dll> <cache dir> <character> <export dir> <out dir>`: his effects as GTA will draw them, as small pictures (a grey world, glows and
//! smoke in the original's place), how many triangles each move takes, and what was to be heard.
use glam::{Mat4, Quat, Vec3};
use std::collections::HashMap;
use tf_host::abi::*;
use tf_host::effects::{self, Sheet};
use tf_host::{fight, space};

const SIZE: usize = 480;
struct Image { w: usize, h: usize, rgba: Vec<[f32; 4]> }

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (l, out) = (Library::load(a[0].as_ref()).unwrap(), std::path::Path::new(&a[4]));
    std::fs::create_dir_all(out).unwrap();
    let doc: serde_json::Value = serde_json::from_slice(&std::fs::read(std::path::Path::new(&a[3]).join("parts.json")).unwrap()).unwrap();
    let names: Vec<String> = doc["effects"].as_object().unwrap().keys().cloned().collect();
    let images: Vec<Image> = names.iter().map(|n| {
        let t = &doc["effects"][n];
        let k = |k: &str| t[k].as_u64().unwrap() as usize;
        picture(k("width"), k("height"), &std::fs::read(std::path::Path::new(&a[3]).join(format!("{}.bin", &n[..20]))).unwrap(), n.len() == 21)
    }).collect();
    l.open_game(None, &a[1]).unwrap();
    // Silent, but everything is worked out.
    l.set_volume(1e-6).unwrap();
    l.open(&a[2], [0., 0.05, 0.], 0., false).unwrap();
    let still = [0., 0.];
    let moves = [("settle", 1., 0, still), ("run", 1.5, 0, [0., 1.]), ("fire-1", 1.2, button::R2, still), ("after", 1.5, 0, still), ("fire-2", 1.4, button::R1, still), ("after", 1.5, 0, still), ("strike", 0.8, button::ATTACK, still), ("after", 1.5, 0, still),
        ("jump", 0.3, button::JUMP, still), ("land", 2.5, 0, still), ("change", 0.1, button::TRANSFORM, still), ("changing", 3., 0, still), ("back", 0.1, button::TRANSFORM, still), ("changing-back", 3., 0, still)];
    let (mut d, mut m) = (vec![], vec![]);
    let mut textures = HashMap::new();
    let mut missing = 0;
    for (what, seconds, buttons, left) in moves {
        let (mut most, mut sum, mut frames) = (0, 0, 0);
        let mut best: (f32, Vec<Sheet>, Vec3, f32) = (-1., vec![], Vec3::ZERO, 0.);
        let (mut spent, mut aimed) = (0f32, Vec3::ZERO);
        for k in 0..(seconds * 60.) as usize {
            let s = l.state().unwrap();
            let at = Quat::from_array(s.rotation) * Vec3::Z * if what == "strike" { 3. } else { 14. } + Vec3::from(s.position);
            let someone = fight::Someone { id: 1, middle: space::to_gta(at) + Vec3::Z, half: 1., radius: 1., ahead: Vec3::ZERO, solid: true, near: true };
            l.set_targets(&someone.targets(Vec3::ZERO, 3.6).collect::<Vec<_>>()).unwrap();
            l.set_aim(Some((at + Vec3::Y).to_array()), true).unwrap();
            let look = |s: &State| { let q = Quat::from_array(s.rotation); (Vec3::from(s.position) + q * Vec3::new(10., 5., 2.), Vec3::from(s.position) + q * Vec3::new(0., 2.5, 6.)) };
            let (eye, at) = look(&s);
            let turned = Quat::from_mat4(&Mat4::look_at_rh(eye, at, Vec3::Y).inverse());
            l.set_camera(Some(&Camera { position: eye.to_array(), rotation: turned.to_array(), fov: 1. })).unwrap();
            l.set_input(&Input { buttons, left, right: still }).unwrap();
            l.advance(1. / 60.).unwrap();
            l.draws(&mut d, &mut m).unwrap();
            let clock = std::time::Instant::now();
            let mut sheets = vec![];
            for d in d.iter().filter(|d| effects::is_effect(d)) {
                let glow = effects::glows(d);
                let p = *textures.entry((d.textures[0], glow)).or_insert_with(|| { let n = effects::name(&l.texture(d.textures[0]).unwrap().1) + if glow { "a" } else { "" }; let p = names.iter().position(|x| *x == n); if p.is_none() { println!("  {n} is not exported"); missing += 1 } p });
                let (Some(p), (v, i)) = (p, l.mesh(d.mesh).unwrap()) else { continue };
                effects::add(&mut sheets, d, &Mat4::from_cols_array(&m[d.first_matrix as usize]), &v, &i, p as u32, eye, Vec3::ZERO);
            }
            let all = sheets.len();
            effects::settle(&mut sheets, space::to_gta(eye));
            spent = spent.max(clock.elapsed().as_secs_f32() * 1e3);
            most = most.max(all); sum += all; frames += 1;
            let weight = sheets.iter().filter(|s| s.glows).count() as f32 * 3. + all as f32;
            if what.starts_with("fire") && k % 9 == 8 { draw(&sheets, &images, space::to_gta(eye), &out.join(format!("{what}-{k:02}.ppm")), space::to_gta(at)); }
            else if weight > best.0 { best = (weight, sheets, eye, k as f32 / 60.); aimed = at; }
        }
        println!("{what}: at most {most} triangles, {} on average, {spent:.1} ms at worst", sum / frames);
        if best.1.len() > 20 && !what.starts_with("fire") { draw(&best.1, &images, space::to_gta(best.2), &out.join(format!("{what}.ppm")), space::to_gta(aimed)); }
    }
    let heard: serde_json::Value = serde_json::from_str(&l.sounds().unwrap()).unwrap();
    println!("heard: {}\nunknown {}, errors {} {}", heard["by_name"], heard["unknown"], heard["load_errors"], heard["error"]);
    println!("{missing} textures missing");
    std::process::exit(i32::from(missing > 0))
}
fn draw(sheets: &[Sheet], images: &[Image], eye: Vec3, file: &std::path::Path, at: Vec3) {
    let view = Mat4::perspective_rh(1., 1., 0.1, 300.) * Mat4::look_at_rh(eye, at, Vec3::Z);
    let mut rgb: Vec<[f32; 3]> = (0..SIZE * SIZE).map(|i| if i / SIZE > SIZE / 2 { [0.22; 3] } else { [0.35, 0.42, 0.5] }).collect();
    for s in sheets {
        let c = s.at.map(|p| view * p.extend(1.));
        if c.iter().any(|c| c.w < 0.1) { continue }
        let p = c.map(|c| glam::Vec2::new((c.x / c.w + 1.) * SIZE as f32 / 2., (1. - c.y / c.w) * SIZE as f32 / 2.));
        let area = (p[1] - p[0]).perp_dot(p[2] - p[0]);
        let (lo, hi) = (p[0].min(p[1]).min(p[2]).max(glam::Vec2::ZERO), p[0].max(p[1]).max(p[2]).min(glam::Vec2::splat(SIZE as f32 - 1.)));
        let image = &images[s.picture as usize];
        for y in lo.y as usize..=hi.y.max(0.) as usize { for x in lo.x as usize..=hi.x.max(0.) as usize {
            let q = glam::Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
            let b: [f32; 3] = std::array::from_fn(|k| (p[(k + 2) % 3] - p[(k + 1) % 3]).perp_dot(q - p[(k + 1) % 3]) / area);
            if b.iter().any(|b| !(*b >= 0.)) { continue }
            let mix = |f: &dyn Fn(usize) -> f32| (0..3).map(|k| b[k] / c[k].w * f(k)).sum::<f32>() / (0..3).map(|k| b[k] / c[k].w).sum::<f32>();
            let (u, v) = (mix(&|k| s.uv[k][0]), mix(&|k| s.uv[k][1]));
            let t = image.rgba[(v.rem_euclid(1.) * image.h as f32) as usize % image.h * image.w + (u.rem_euclid(1.) * image.w as f32) as usize % image.w];
            let alpha = t[3] * mix(&|k| f32::from(s.colour[k][3]) / 255.);
            let o = &mut rgb[y * SIZE + x];
            for n in 0..3 { o[n] = o[n] * (1. - alpha) + alpha * t[n] * mix(&|k| f32::from(s.colour[k][n]) / 255.); }
        } }
    }
    let mut out = format!("P6 {SIZE} {SIZE} 255\n").into_bytes();
    out.extend(rgb.iter().flatten().map(|v| (v * 255.).min(255.) as u8));
    std::fs::write(file, out).unwrap();
}
/// A BC3 texture's largest level; for glows the brightness goes into the alpha, as in the pack.
fn picture(w: usize, h: usize, data: &[u8], glows: bool) -> Image {
    let mut rgba = vec![[0f32; 4]; w * h];
    for (n, b) in data.as_chunks::<16>().0.iter().take(w / 4 * (h / 4)).enumerate() {
        let (a0, a1) = (f32::from(b[0]), f32::from(b[1]));
        let bits = u64::from_le_bytes([b[2], b[3], b[4], b[5], b[6], b[7], 0, 0]);
        let open = |c: u16| [f32::from(c >> 11) / 31., f32::from(c >> 5 & 63) / 63., f32::from(c & 31) / 31.];
        let (p, q) = (open(u16::from_le_bytes([b[8], b[9]])), open(u16::from_le_bytes([b[10], b[11]])));
        let c = u32::from_le_bytes([b[12], b[13], b[14], b[15]]);
        for i in 0..16 {
            let k = (bits >> (3 * i) & 7) as f32;
            let a = match k as u8 { 0 => a0, 1 => a1, 6 if a0 <= a1 => 0., 7 if a0 <= a1 => 255., _ if a0 > a1 => ((8. - k) * a0 + (k - 1.) * a1) / 7., _ => ((6. - k) * a0 + (k - 1.) * a1) / 5. } / 255.;
            let mix = [1., 0., 2. / 3., 1. / 3.][(c >> (2 * i) & 3) as usize];
            let x: [f32; 3] = std::array::from_fn(|k| p[k] * mix + q[k] * (1. - mix));
            let top = x[0].max(x[1]).max(x[2]);
            rgba[(n / (w / 4) * 4 + i / 4) * w + n % (w / 4) * 4 + i % 4] = if !glows { [x[0], x[1], x[2], a] } else if top > 0. { [x[0] / top, x[1] / top, x[2] / top, a * top] } else { [0.; 4] };
        }
    }
    Image { w, h, rgba }
}
