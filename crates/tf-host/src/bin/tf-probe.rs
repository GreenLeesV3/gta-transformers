//! Measures how a character is built: `tf-probe <dll> <cache dir> <character>`.
//! Draws, joints, skin weights, scales and textures in every form, without a window.
use glam::Mat4;
use std::collections::{BTreeMap, BTreeSet};
use tf_host::abi::{Input, Library, Triangle, button, terrain, text};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    let [_, dll, cache, character] = args.as_slice() else { return Err("tf-probe <dll> <cache dir> <character>".into()) };
    let lib = Library::load(dll.as_ref()).map_err(|e| e.to_string())?;
    let run = |e: tf_host::abi::Error| e.to_string();
    let names = lib.open_game(None, cache).map_err(run)?;
    println!("{} definitions", names.len());
    let t = std::time::Instant::now();
    lib.open(character, [0.; 3], 0., false).map_err(run)?;
    println!("open {:.0} ms", t.elapsed().as_secs_f64() * 1e3);
    let s = 400.;
    let ground = [[[-s, 0., -s], [-s, 0., s], [s, 0., s]], [[-s, 0., -s], [s, 0., s], [s, 0., -s]]];
    lib.set_world(&ground.map(|vertices| Triangle { vertices, class: terrain::TARMAC })).map_err(run)?;
    let mut seen: BTreeMap<u32, String> = BTreeMap::new();
    let mut textures = BTreeSet::new();
    let (mut draws, mut matrices) = (vec![], vec![]);
    let steps: [(&str, f32, u32, [f32; 2]); 9] = [
        ("stand", 1.0, 0, [0., 0.]),
        ("run", 1.5, 0, [0., 1.]),
        ("jump", 0.7, button::JUMP, [0., 1.]),
        ("attack", 1.0, button::ATTACK, [0., 0.]),
        ("shoot", 0.7, button::R2, [0., 0.]),
        ("settle", 1.0, 0, [0., 0.]),
        ("press transform", 0.1, button::TRANSFORM, [0., 0.]),
        ("transforming", 2.5, 0, [0., 0.]),
        ("drive", 2.5, button::JUMP, [0.3, 0.]),
    ];
    let mut worst: f64 = 0.;
    for (label, seconds, buttons, left) in steps {
        lib.set_input(&Input { buttons, left, right: [0.; 2] }).map_err(run)?;
        let (mut lo, mut hi) = (f32::MAX, 0f32);
        let mut counts = BTreeSet::new();
        let mut blends: BTreeMap<u32, usize> = BTreeMap::new();
        let mut shear: f32 = 0.;
        for _ in 0..(seconds * 60.) as usize {
            let t = std::time::Instant::now();
            lib.advance(1. / 60.).map_err(run)?;
            lib.draws(&mut draws, &mut matrices).map_err(run)?;
            worst = worst.max(t.elapsed().as_secs_f64() * 1e3);
            counts.insert(draws.len());
            for d in &draws {
                *blends.entry(d.blend).or_default() += 1;
                for m in &matrices[d.first_matrix as usize..(d.first_matrix + d.matrix_count) as usize] {
                    let m = Mat4::from_cols_array(m);
                    let (x, y, z) = (m.x_axis.truncate(), m.y_axis.truncate(), m.z_axis.truncate());
                    for a in [x, y, z] {
                        lo = lo.min(a.length());
                        hi = hi.max(a.length());
                    }
                    if d.blend < 2 {
                        shear = shear.max(x.normalize_or_zero().dot(y.normalize_or_zero()).abs());
                    }
                }
                if seen.contains_key(&d.mesh) && d.mesh_revision == 0 {
                    continue;
                }
                textures.extend(d.textures.iter().copied().filter(|t| *t != 0));
                let (v, i) = lib.mesh(d.mesh).map_err(run)?;
                let joints: BTreeSet<u16> = v.iter().flat_map(|v| (0..4).filter(|j| v.weights[*j] > 0.).map(|j| v.joints[j])).collect();
                let soft = v.iter().filter(|v| v.weights.iter().filter(|w| **w > 0.001).count() > 1).count();
                let split = i.chunks_exact(3).filter(|t| t.iter().map(|i| top(&v[*i as usize])).collect::<BTreeSet<_>>().len() > 1).count();
                seen.entry(d.mesh).or_insert_with(|| {
                    format!(
                        "mesh {:>4} rev {:>3} {:>6} v {:>6} t  skinned {} joints {:>3}  soft vertices {soft}  mixed triangles {split}  blend {} cull {} tex {:?} first seen: {label}",
                        d.mesh, d.mesh_revision, v.len(), i.len() / 3, d.flags & 1, joints.len(), d.blend, d.cull, d.textures
                    )
                });
            }
        }
        let st = lib.state().map_err(run)?;
        println!(
            "{label:<16} body {} phase {:<10} model {:<18} y {:6.2} draws {counts:?} blends {blends:?} matrix scale {lo:.3}..{hi:.3} shear {shear:.3}",
            st.body, text(&st.phase), text(&st.model), st.position[1]
        );
    }
    println!("slowest frame {worst:.1} ms");
    for m in seen.values() {
        println!("{m}");
    }
    for t in textures {
        let i = lib.texture_info(t).map_err(run)?;
        println!("texture {t}: {}x{} layers {} mips {} format {} edges {}/{}", i.width, i.height, i.layers, i.mips, i.dxgi_format, i.address_u, i.address_v);
    }
    println!("bones: {}", lib.bones().map_err(run)?.iter().map(|b| text(&b.name)).collect::<Vec<_>>().join(" "));
    lib.close().map_err(run)?;
    Ok(())
}
fn top(v: &tf_host::abi::Vertex) -> u16 {
    let k = (0..4).max_by(|a, b| v.weights[*a].total_cmp(&v.weights[*b])).unwrap();
    v.joints[k]
}
