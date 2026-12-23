//! `tf-climb <dll> <cache dir> <character>`: climbing a plain wall, and what replacing the world does to him meanwhile.
use glam::Vec3;
use std::time::Instant;
use tf_host::abi::{Input, Library, Triangle, button, terrain, text};

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    let [_, dll, cache, character] = args.as_slice() else { return Err("tf-climb <dll> <cache dir> <character>".into()) };
    let run = |e: tf_host::abi::Error| e.to_string();
    let lib = Library::load(dll.as_ref()).map_err(run)?;
    lib.open_game(None, cache).map_err(run)?;
    lib.open(character, [0.; 3], 0., false).map_err(run)?;
    let quad = |p: [[f32; 3]; 4], class| [Triangle { vertices: [p[0], p[1], p[2]], class }, Triangle { vertices: [p[0], p[2], p[3]], class }];
    // Ground, and a tower 40 m high whose near face is at z = 12.
    let mut world = quad([[-200., 0., -200.], [-200., 0., 200.], [200., 0., 200.], [200., 0., -200.]], terrain::TARMAC).to_vec();
    world.extend(quad([[-20., 0., 12.], [-20., 40., 12.], [20., 40., 12.], [20., 0., 12.]], terrain::BUILDING));
    world.extend(quad([[-20., 40., 12.], [-20., 40., 40.], [20., 40., 40.], [20., 40., 12.]], terrain::TARMAC));
    let up = |t: &Triangle| (Vec3::from(t.vertices[1]) - Vec3::from(t.vertices[0])).cross(Vec3::from(t.vertices[2]) - Vec3::from(t.vertices[0])).normalize();
    println!("normals: ground {} wall {} roof {}", up(&world[0]), up(&world[2]), up(&world[4]));
    lib.set_world(&world).map_err(run)?;
    let mut last = String::new();
    let mut top = 0f32;
    let mut resets = 0;
    for frame in 0..900 {
        let jump = (50..70).contains(&frame);
        lib.set_input(&Input { buttons: if jump { button::JUMP } else { 0 }, left: if frame > 20 { [0., 1.] } else { [0.; 2] }, right: [0.; 2] }).map_err(run)?;
        // The camera behind him, so that forward is towards the wall.
        let st = lib.state().map_err(run)?;
        lib.set_camera(Some(&tf_host::abi::Camera { position: [st.position[0], st.position[1] + 4., st.position[2] - 9.], rotation: [0., 1., 0., 0.], fov: 0.9 })).map_err(run)?;
        if text(&st.phase).contains("climb") && frame % 45 == 0 {
            let before = st.position;
            let clock = Instant::now();
            lib.set_world(&world).map_err(run)?;
            resets += 1;
            println!("  {frame}: world replaced while {} at {before:.2?} ({:.2} ms)", text(&st.phase), clock.elapsed().as_secs_f32() * 1e3);
        }
        lib.advance(1. / 60.).map_err(run)?;
        let st = lib.state().map_err(run)?;
        top = top.max(st.position[1]);
        let now = format!("{} native {}", text(&st.phase), st.native_state);
        if now != last {
            println!("{frame}: {now} at {:.2?}", st.position);
            last = now;
        }
    }
    let st = lib.state().map_err(run)?;
    println!("highest {top:.1} m, {resets} replacements, ends {} at {:.2?}", text(&st.phase), st.position);
    lib.close().map_err(run)
}
