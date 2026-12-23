//! `tf-probe2 <dll> <cache dir> <character> <seconds>`: how long until the car form is complete (wheels and lamps are read
//! in the background), and at which scale each of its parts is drawn.
use glam::Mat4;
use std::time::{Duration, Instant};
use tf_host::abi::{Input, Library, Triangle, button, terrain, text};
use tf_host::parts;

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    let [_, dll, cache, character, seconds] = args.as_slice() else { return Err("tf-probe2 <dll> <cache dir> <character> <seconds>".into()) };
    let run = |e: tf_host::abi::Error| e.to_string();
    let lib = Library::load(dll.as_ref()).map_err(run)?;
    lib.open_game(None, cache).map_err(run)?;
    lib.open(character, [0.; 3], 0., false).map_err(run)?;
    let s = 900.;
    let ground = [[[-s, 0., -s], [-s, 0., s], [s, 0., s]], [[-s, 0., -s], [s, 0., s], [s, 0., -s]]];
    lib.set_world(&ground.map(|vertices| Triangle { vertices, class: terrain::TARMAC })).map_err(run)?;
    let start = Instant::now();
    let (mut draws, mut matrices, mut last, mut frame) = (vec![], vec![], usize::MAX, 0);
    while start.elapsed() < Duration::from_secs(seconds.parse().map_err(|_| "seconds?")?) {
        lib.set_input(&Input { buttons: if (60..64).contains(&frame) { button::TRANSFORM } else { 0 }, ..Default::default() }).map_err(run)?;
        lib.advance(1. / 60.).map_err(run)?;
        lib.draws(&mut draws, &mut matrices).map_err(run)?;
        let model = text(&lib.state().map_err(run)?.model);
        let n = draws.iter().filter(|d| d.mesh_revision == 0).count();
        if model.ends_with("Car") && n != last {
            println!("{:.1} s, frame {frame}: {n} fixed meshes", start.elapsed().as_secs_f32());
            for d in draws.iter().filter(|d| d.mesh_revision == 0) {
                let m = Mat4::from_cols_array(&matrices[d.first_matrix as usize]);
                println!("  mesh {} blend {} cull {} tex {:?} part {} scale {:.3} {:.3} {:.3} det {:.2} at {:.2}", d.mesh, d.blend, d.cull, d.textures, parts::is_part(d), m.x_axis.length(), m.y_axis.length(), m.z_axis.length(), m.determinant(), m.w_axis.truncate());
            }
            last = n;
        }
        frame += 1;
        std::thread::sleep(Duration::from_millis(10));
    }
    lib.close().map_err(run)
}
