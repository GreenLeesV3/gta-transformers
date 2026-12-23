//! What the library draws of his weapons, dust and sparks, as flat coloured triangles with a picture: GTA draws those itself.
//! GTA only knows one way to blend them. What the original adds to the picture (glows) gets its own copy of the texture,
//! made by the pack tool, whose brightness has moved into its alpha.
use crate::abi::{Draw, Vertex, blend};
use crate::{parts, space};
use glam::{Mat4, Vec3};

/// One triangle: GTA axes, its picture's place in the pack's list, red green blue alpha at each corner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sheet {
    pub picture: u32,
    pub glows: bool,
    pub at: [Vec3; 3],
    pub uv: [[f32; 2]; 3],
    pub colour: [[u8; 4]; 3],
}
/// The most GTA is given in one frame **[guessed: GTA's own limit is not known]**.
pub const MOST: usize = 900;
/// Fainter than this nobody sees it.
const FAINT: f32 = 0.012;

/// Marks on the ground (alpha, front only) are left out: GTA's ground is not exactly where its collision is.
pub fn is_effect(d: &Draw) -> bool {
    !parts::is_part(d) && d.textures[0] != 0 && d.flags & 1 == 0 && (d.blend == blend::ADD || d.blend == blend::ALPHA && d.cull != 0)
}
pub fn glows(d: &Draw) -> bool { d.blend == blend::ADD }
/// A texture's name in the pack, from its contents.
pub fn name(bytes: &[u8]) -> String {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for b in bytes.as_chunks::<8>().0 { h = (h ^ u64::from_le_bytes(*b)).wrapping_mul(0x100_0000_01b3).rotate_left(29) }
    format!("tfx_{h:016x}")
}
/// The visible triangles of one draw, turned towards the camera, which looks from `eye` (library axes).
pub fn add(out: &mut Vec<Sheet>, d: &Draw, m: &Mat4, vertices: &[Vertex], indices: &[u32], picture: u32, eye: Vec3, origin: Vec3) {
    // Vertex colours count twice in the original.
    let fade = d.params[2][3] * d.params[4][0];
    let tint = |v: &Vertex| {
        let c = v.color.map(|c| (2. * c).clamp(0., 1.));
        let mut c = [c[0], c[1], c[2], c[3] * fade];
        if glows(d) {
            let top = c[0].max(c[1]).max(c[2]);
            c = if top > 1e-3 { [c[0] / top, c[1] / top, c[2] / top, c[3] * top] } else { [0.; 4] };
        }
        c
    };
    for t in indices.as_chunks::<3>().0 {
        let v = t.map(|i| &vertices[i as usize]);
        let c = v.map(tint);
        if c.iter().all(|c| !(c[3] > FAINT)) { continue }
        let p = v.map(|v| m.transform_point3(v.position.into()));
        if p.iter().any(|p| !p.is_finite()) { continue }
        let side = (p[1] - p[0]).cross(p[2] - p[0]);
        if side.length_squared() < 1e-7 { continue }
        let order = if side.dot(eye - p[0]) < 0. { if d.cull == 1 { continue } [0, 2, 1] } else { [0, 1, 2] };
        out.push(Sheet {
            picture,
            glows: glows(d),
            at: order.map(|k| space::to_gta(p[k]) + origin),
            uv: order.map(|k| v[k].uv),
            colour: order.map(|k| c[k].map(|x| (x.clamp(0., 1.) * 255.).round() as u8)),
        });
    }
}
/// Smoke first, glows over it; if there are too many, the ones that fill most of the picture stay.
pub fn settle(out: &mut Vec<Sheet>, eye: Vec3) {
    if out.len() > MOST {
        let weight = |s: &Sheet| (s.at[1] - s.at[0]).cross(s.at[2] - s.at[0]).length() / (s.at[0] - eye).length_squared().max(1.) * s.colour.iter().map(|c| f32::from(c[3])).sum::<f32>();
        out.sort_by(|a, b| weight(b).total_cmp(&weight(a)));
        out.truncate(MOST);
    }
    out.sort_by(|a, b| a.glows.cmp(&b.glows).then((b.at[0] - eye).length_squared().total_cmp(&(a.at[0] - eye).length_squared())));
}
#[cfg(test)]
mod tests {
    use super::*;
    fn triangle() -> [Vertex; 3] {
        [[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]].map(|position| Vertex { position, color: [0.5, 0.25, 0., 0.5], ..Default::default() })
    }
    fn draw(blend: u32) -> Draw {
        let mut d = Draw { blend, cull: 2, textures: [1, 0, 0, 0, 0], ..Default::default() };
        (d.params[2][3], d.params[4][0]) = (1., 0.5);
        d
    }
    #[test]
    fn sheets_face_the_camera_and_glows_carry_their_light_in_alpha() {
        let mut out = vec![];
        for eye in [Vec3::Z * 5., Vec3::Z * -5.] {
            add(&mut out, &draw(blend::ALPHA), &Mat4::IDENTITY, &triangle(), &[0, 1, 2], 3, eye, Vec3::ZERO);
            let s = out.pop().unwrap();
            assert!((s.at[1] - s.at[0]).cross(s.at[2] - s.at[0]).dot(space::to_gta(eye)) > 0.);
            assert_eq!((s.picture, s.colour[0]), (3, [255, 128, 0, 128]));
        }
        let dim = triangle().map(|v| Vertex { color: [0.25, 0.125, 0., 0.5], ..v });
        add(&mut out, &draw(blend::ADD), &Mat4::IDENTITY, &dim, &[0, 1, 2], 0, Vec3::Z, Vec3::ZERO);
        assert_eq!(out.pop().unwrap().colour[0], [255, 128, 0, 64]);
        add(&mut out, &draw(blend::ALPHA), &Mat4::ZERO, &triangle(), &[0, 1, 2], 0, Vec3::Z, Vec3::ZERO);
        let none = triangle().map(|v| Vertex { color: [1., 1., 1., 0.], ..v });
        add(&mut out, &draw(blend::ALPHA), &Mat4::IDENTITY, &none, &[0, 1, 2], 0, Vec3::Z, Vec3::ZERO);
        assert!(out.is_empty());
    }
    #[test]
    fn of_too_many_the_biggest_stay_and_glows_come_last() {
        let one = |size: f32, glows| Sheet { picture: 0, glows, at: [Vec3::Y * 10., Vec3::new(size, 10., 0.), Vec3::new(0., 10., size)], uv: [[0.; 2]; 3], colour: [[255; 4]; 3] };
        let mut out: Vec<_> = (0..MOST + 50).map(|k| one(if k % 40 == 0 { 3. } else { 0.1 }, k % 2 == 0)).collect();
        settle(&mut out, Vec3::ZERO);
        assert_eq!(out.len(), MOST);
        assert_eq!(out.iter().filter(|s| s.at[1].x > 1.).count(), (MOST + 50usize).div_ceil(40));
        assert!(out.is_sorted_by_key(|s| s.glows));
    }
}
