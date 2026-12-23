//! A character's solid meshes as rigid GTA models: what is a part, what it is called, and where it goes.
//! The exporter and the game use the same code, so a mesh always finds the model made from it.
use crate::abi::{Draw, Vertex, blend};
use crate::space;
use glam::{Mat3, Mat4, Quat, Vec3};

/// Below this size a part is hidden: parts grow from nothing while he changes, and GTA cannot scale an object.
pub const SMALLEST: f32 = 0.5;

/// Solid things become models. Glows, trails, flashes and particles are drawn another way.
pub fn is_part(d: &Draw) -> bool {
    match d.blend {
        blend::OPAQUE | blend::MASK => true,
        // Lamps, glass and weapons that fade in: they have a highlight map, effects never do.
        blend::ALPHA => d.textures[2] != 0,
        _ => false,
    }
}

pub struct Part {
    /// The joint (0 for a mesh with one matrix) whose matrix moves it.
    pub joint: usize,
    pub name: String,
    /// GTA axes, relative to the part's own origin.
    pub positions: Vec<Vec3>,
    pub normals: Vec<Vec3>,
    pub tangents: Vec<[f32; 4]>,
    pub uvs: Vec<[f32; 2]>,
    pub indices: Vec<u32>,
    pub centre: Vec3,
    pub radius: f32,
}

/// The models of one mesh. A skinned mesh gives one per joint; a triangle goes with most of its corners.
/// `mirrored`: for matrices that mirror, which an object cannot do, so the model itself is mirrored.
pub fn split(d: &Draw, vertices: &[Vertex], indices: &[u32], mirrored: bool) -> Vec<Part> {
    let skinned = d.flags & 1 != 0;
    let joint = |i: u32| {
        let v = &vertices[i as usize];
        if !skinned { return 0 }
        v.joints[(0..4).max_by(|a, b| v.weights[*a].total_cmp(&v.weights[*b])).unwrap()] as usize
    };
    let mut groups = std::collections::BTreeMap::<usize, Vec<[u32; 3]>>::new();
    for t in indices.as_chunks::<3>().0 {
        let j = t.map(joint);
        groups.entry(if j[1] == j[2] { j[1] } else { j[0] }).or_default().push(*t);
    }
    groups.into_iter().filter_map(|(joint, triangles)| part(d, vertices, &triangles, joint, mirrored)).collect()
}

fn part(d: &Draw, vertices: &[Vertex], triangles: &[[u32; 3]], joint: usize, mirrored: bool) -> Option<Part> {
    let flip = |v: Vec3| if mirrored { Vec3::new(-v.x, v.y, v.z) } else { v };
    let mut p = Part {
        joint,
        name: String::new(),
        positions: vec![],
        normals: vec![],
        tangents: vec![],
        uvs: vec![],
        indices: vec![],
        centre: Vec3::ZERO,
        radius: 0.,
    };
    let sides: &[bool] = if d.cull == 2 { &[false, true] } else { &[false] };
    for back in sides {
        let mut seen = std::collections::HashMap::new();
        for t in triangles {
            let c = t.map(|i| Vec3::from(vertices[i as usize].position));
            if (c[1] - c[0]).cross(c[2] - c[0]).length_squared() < 1e-14 { continue }
            // Mirroring and the back side each turn the winding round once; so does "front faces culled".
            let turn = mirrored ^ back ^ (d.cull == 1);
            for i in if turn { [t[0], t[2], t[1]] } else { *t } {
                let at = *seen.entry(i).or_insert_with(|| {
                    let v = &vertices[i as usize];
                    let sign = if *back { -1. } else { 1. };
                    p.positions.push(space::to_gta(flip(v.position.into())));
                    p.normals.push(space::to_gta(flip(v.normal.into())).normalize_or(Vec3::Z) * sign);
                    let t = space::to_gta(flip(Vec3::new(v.tangent[0], v.tangent[1], v.tangent[2])));
                    let hand = if v.tangent[3] < 0. { -1. } else { 1. } * if mirrored { -1. } else { 1. };
                    p.tangents.push([t.x, t.y, t.z, hand]);
                    p.uvs.push(v.uv);
                    p.positions.len() as u32 - 1
                });
                p.indices.push(at);
            }
        }
    }
    if p.indices.is_empty() { return None }
    let (lo, hi) = p.positions.iter().fold((Vec3::MAX, Vec3::MIN), |(l, h), v| (l.min(*v), h.max(*v)));
    p.centre = (lo + hi) / 2.;
    p.radius = p.positions.iter().map(|v| v.distance(p.centre)).fold(0., f32::max);
    p.name = name(&p, d);
    Some(p)
}

/// From the contents, because the library's ids change from session to session.
fn name(p: &Part, d: &Draw) -> String {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    let mut eat = |x: u32| {
        for b in x.to_le_bytes() {
            h = (h ^ b as u64).wrapping_mul(0x100_0000_01b3);
        }
    };
    p.indices.iter().for_each(|i| eat(*i));
    for (v, uv) in p.positions.iter().zip(&p.uvs) {
        // + 0.0 turns -0 into 0.
        [v.x, v.y, v.z, uv[0], uv[1]].iter().for_each(|x| eat((x + 0.).to_bits()));
    }
    eat(d.cull);
    format!("tf_{h:016x}")
}

/// Where a part's object goes: GTA axes, relative to the library's origin.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub position: Vec3,
    pub rotation: Quat,
}

/// Too small to show, or not a number: such a matrix says nothing about mirroring either.
pub fn hidden(m: &Mat4) -> bool {
    !m.is_finite() || !(Mat3::from_mat4(*m).determinant().abs() >= SMALLEST.powi(3))
}
pub fn mirrors(m: &Mat4) -> bool {
    Mat3::from_mat4(*m).determinant() < 0.
}
/// The nearest rotation to the library's matrix, turned about the part's own middle. None: too small to show.
pub fn pose(m: &Mat4, mirrored: bool, centre: Vec3) -> Option<Pose> {
    let mut m = *m;
    if mirrored { m.x_axis = -m.x_axis }
    let m = space::matrix_to_gta(m);
    let a = Mat3::from_mat4(m);
    if hidden(&m) { return None }
    let size = a.determinant().abs().cbrt();
    // Higham's iteration: the average with the inverse transpose settles on the nearest rotation.
    let mut r = a * (1. / size);
    for _ in 0..8 {
        r = (r + r.inverse().transpose()) * 0.5;
    }
    let rotation = Quat::from_mat3(&r).normalize();
    (rotation.is_finite()).then(|| Pose { position: m.transform_point3(centre) - rotation * centre, rotation })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mesh() -> (Vec<Vertex>, Vec<u32>) {
        let p = [[0., 0., 0.], [1., 0., 0.], [0., 2., 0.], [0., 0., 3.]];
        let v = p.map(|position| Vertex { position, normal: Vec3::from(position).normalize_or(Vec3::Y).into(), weights: [1., 0., 0., 0.], ..Default::default() });
        (v.to_vec(), vec![0, 2, 1, 0, 1, 3, 0, 3, 2, 1, 2, 3])
    }
    /// The signed volume: positive when the outside is counter-clockwise.
    fn volume(p: &Part) -> f32 {
        p.indices.chunks(3).map(|t| p.positions[t[0] as usize].cross(p.positions[t[1] as usize]).dot(p.positions[t[2] as usize])).sum()
    }
    #[test]
    fn placed_parts_land_where_the_library_draws_them() {
        let (v, i) = mesh();
        let turn = Mat4::from_rotation_translation(Quat::from_euler(glam::EulerRot::YXZ, 0.7, -1.1, 2.), Vec3::new(3., -4., 5.));
        for m in [turn, turn * Mat4::from_scale(Vec3::new(-1., 1., 1.)), turn * Mat4::from_scale(Vec3::new(1., 1., -1.))] {
            let mirrored = mirrors(&m);
            let part = &split(&Draw::default(), &v, &i, mirrored)[0];
            assert!(volume(part) > 0., "outside faces out");
            let pose = pose(&m, mirrored, part.centre).unwrap();
            let mut want: Vec<Vec3> = v.iter().map(|v| space::to_gta(m.transform_point3(v.position.into()))).collect();
            for p in &part.positions {
                let at = pose.rotation * *p + pose.position;
                let k = want.iter().position(|w| w.distance(at) < 1e-4).expect("a corner is off");
                want.swap_remove(k);
            }
            assert!(want.is_empty());
        }
    }
    #[test]
    fn scale_keeps_the_middle_and_nothing_is_shown_too_small() {
        let c = Vec3::new(0.5, 1., -2.);
        let m = Mat4::from_translation(Vec3::new(1., 2., 3.)) * Mat4::from_scale(Vec3::splat(0.8));
        let p = pose(&m, false, c).unwrap();
        assert!((p.rotation * c + p.position).distance(space::matrix_to_gta(m).transform_point3(c)) < 1e-5);
        assert_eq!(pose(&Mat4::from_scale(Vec3::splat(0.2)), false, c), None);
        assert_eq!(pose(&Mat4::ZERO, false, c), None);
        assert_eq!(pose(&Mat4::from_scale(Vec3::splat(f32::NAN)), false, c), None);
    }
    #[test]
    fn two_sided_parts_have_both_sides_and_names_follow_the_contents() {
        let (v, i) = mesh();
        let one = &split(&Draw::default(), &v, &i, false)[0];
        let two = &split(&Draw { cull: 2, ..Default::default() }, &v, &i, false)[0];
        assert_eq!(two.indices.len(), one.indices.len() * 2);
        assert!(volume(two).abs() < 1e-5);
        assert_eq!(one.name, split(&Draw { id: 9, mesh: 44, ..Default::default() }, &v, &i, false)[0].name);
        assert_ne!(one.name, two.name);
        assert_ne!(one.name, split(&Draw::default(), &v, &i, true)[0].name);
        assert_eq!(one.name.len(), 19);
    }
}
