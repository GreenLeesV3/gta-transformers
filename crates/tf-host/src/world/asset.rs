//! GTA's static collision as exported by `tools/world-export` (GSCOL001): bounds made of triangles, boxes,
//! spheres, capsules and cylinders, turned into triangles.
//!
//! The format, the box reconstruction and the culling come from the author's own gta-skate-bridge
//! (`src/world_assets.rs`, `src/native_primitives.rs`). Curves are coarser here: a robot of five metres needs
//! no millimetre on a lamp post.
use glam::{Mat4, Vec3};

pub struct Leaf {
    pub transform: Mat4,
    pub flags: [u32; 2],
    pub vertices: Vec<Vec3>,
    /// The 16 bytes of the game's polygon and its material words; the low byte of the first is the material.
    pub polygons: Vec<([u8; 16], [u32; 2])>,
}
pub struct Asset {
    pub leaves: Vec<Leaf>,
}
#[derive(Clone, Copy, Debug)]
pub struct Face {
    pub points: [Vec3; 3],
    pub material: u8,
}
#[derive(Clone, Copy, Debug)]
pub struct Region {
    pub min: Vec3,
    pub max: Vec3,
}
impl Region {
    pub fn intersects(self, other: Self) -> bool {
        self.min.cmple(other.max).all() && self.max.cmpge(other.min).all()
    }
    pub fn of(points: impl IntoIterator<Item = Vec3>) -> Self {
        points.into_iter().fold(Self { min: Vec3::INFINITY, max: Vec3::NEG_INFINITY }, |r, p| Self { min: r.min.min(p), max: r.max.max(p) })
    }
    fn transformed(self, m: Mat4) -> Self {
        Self::of((0..8).map(|b| {
            let pick = |bit: usize, a: f32, c: f32| if b & bit == 0 { a } else { c };
            m.transform_point3(Vec3::new(pick(1, self.min.x, self.max.x), pick(2, self.min.y, self.max.y), pick(4, self.min.z, self.max.z)))
        }))
    }
}

/// Interaction volumes of leaves and bushes, not a rigid canopy.
const FOLIAGE_ONLY: u32 = 1 << 19;
/// Largest distance between a curve and its triangles, metres.
const CHORD: f32 = 0.03;

struct Reader<'a>(&'a [u8]);
impl<'a> Reader<'a> {
    fn take<const N: usize>(&mut self) -> Result<[u8; N], String> {
        let (head, rest) = self.0.split_first_chunk::<N>().ok_or("truncated collision asset")?;
        self.0 = rest;
        Ok(*head)
    }
    fn u32(&mut self) -> Result<u32, String> {
        Ok(u32::from_le_bytes(self.take()?))
    }
    fn float(&mut self) -> Result<f32, String> {
        let v = f32::from_bits(self.u32()?);
        v.is_finite().then_some(v).ok_or_else(|| "non-finite collision value".into())
    }
}
impl Asset {
    pub fn decode(bytes: &[u8]) -> Result<Self, String> {
        let mut r = Reader(bytes);
        if r.take::<8>()? != *b"GSCOL001" {
            return Err("not a collision asset of version 1".into());
        }
        let count = r.u32()?;
        if count > 65536 {
            return Err("too many leaves".into());
        }
        let mut leaves = Vec::with_capacity(count as usize);
        for _ in 0..count {
            let mut m = [0.; 16];
            for f in &mut m {
                *f = r.float()?;
            }
            let transform = Mat4::from_cols_array(&m);
            if transform.determinant().abs() < 1e-9 || transform.row(3) != glam::Vec4::W {
                return Err("not an affine transform".into());
            }
            let flags = [r.u32()?, r.u32()?];
            let (nv, np) = (r.u32()? as usize, r.u32()? as usize);
            if nv > 65536 || np > 65536 || nv * 12 + np * 24 > r.0.len() {
                return Err("counts exceed the file".into());
            }
            let vertices = (0..nv).map(|_| Ok(Vec3::new(r.float()?, r.float()?, r.float()?))).collect::<Result<_, String>>()?;
            let polygons = (0..np).map(|_| Ok((r.take()?, [r.u32()?, r.u32()?]))).collect::<Result<_, String>>()?;
            leaves.push(Leaf { transform, flags, vertices, polygons });
        }
        if !r.0.is_empty() {
            return Err("trailing bytes".into());
        }
        Ok(Self { leaves })
    }
    /// The solid triangles inside a region, in world space, counter-clockwise from outside. Answers how many
    /// primitives could not be read: they are missing from the ground.
    pub fn cook(&self, instance: Mat4, region: Region, out: &mut Vec<Face>) -> usize {
        let mut rejected = 0;
        let mut local = vec![];
        for leaf in &self.leaves {
            if leaf.flags[0] == FOLIAGE_ONLY {
                continue;
            }
            let m = instance * leaf.transform;
            let mirrored = m.determinant() < 0.;
            for (poly, material) in &leaf.polygons {
                let Some(bounds) = bounds(leaf, poly) else {
                    rejected += 1;
                    continue;
                };
                if !region.intersects(bounds.transformed(m)) {
                    continue;
                }
                local.clear();
                if !triangles(leaf, poly, &mut local) {
                    rejected += 1;
                    continue;
                }
                for t in &local {
                    let mut p = t.map(|p| m.transform_point3(p));
                    if mirrored {
                        p.swap(1, 2);
                    }
                    if region.intersects(Region::of(p)) && (p[1] - p[0]).cross(p[2] - p[0]).length_squared() > 1e-12 {
                        out.push(Face { points: p, material: material[0] as u8 });
                    }
                }
            }
        }
        rejected
    }
}
fn vertex(leaf: &Leaf, poly: &[u8; 16], at: usize) -> Option<Vec3> {
    leaf.vertices.get(u16::from_le_bytes([poly[at], poly[at + 1]]) as usize & 0x7fff).copied()
}
fn radius(poly: &[u8; 16]) -> Option<f32> {
    let r = f32::from_le_bytes([poly[4], poly[5], poly[6], poly[7]]);
    (r.is_finite() && r >= 0.001).then_some(r)
}
fn bounds(leaf: &Leaf, poly: &[u8; 16]) -> Option<Region> {
    let v = |at| vertex(leaf, poly, at);
    match poly[0] & 7 {
        0 => Some(Region::of([v(4)?, v(6)?, v(8)?])),
        3 => Some(Region::of(corners(v(4)?, edges([v(4)?, v(6)?, v(8)?, v(10)?])))),
        kind @ (1 | 2 | 4) => {
            let r = Vec3::splat(radius(poly)?);
            let a = v(2)?;
            let b = if kind == 1 { a } else { v(8)? };
            Some(Region { min: a.min(b) - r, max: a.max(b) + r })
        }
        _ => None,
    }
}
/// A box is stored as four alternating corners. They need not be at right angles.
fn edges(p: [Vec3; 4]) -> [Vec3; 3] {
    let [a, b, c] = [p[1], p[2], p[3]].map(|q| q.as_dvec3() - p[0].as_dvec3());
    let first = (b + c - a) * 0.5;
    [first, b - first, c - first].map(|v| v.as_vec3())
}
fn corners(origin: Vec3, e: [Vec3; 3]) -> [Vec3; 8] {
    std::array::from_fn(|bits| origin + (0..3).filter(|i| bits >> i & 1 != 0).map(|i| e[i]).sum::<Vec3>())
}
fn triangles(leaf: &Leaf, poly: &[u8; 16], out: &mut Vec<[Vec3; 3]>) -> bool {
    let v = |at| vertex(leaf, poly, at);
    match poly[0] & 7 {
        0 => {
            let (Some(a), Some(b), Some(c)) = (v(4), v(6), v(8)) else { return false };
            out.push([a, b, c]);
            true
        }
        3 => {
            let (Some(a), Some(b), Some(c), Some(d)) = (v(4), v(6), v(8), v(10)) else { return false };
            let p = corners(a, edges([a, b, c, d]));
            let centre = (p[0] + p[7]) * 0.5;
            for q in [[0, 1, 3, 2], [4, 6, 7, 5], [0, 4, 5, 1], [2, 3, 7, 6], [0, 2, 6, 4], [1, 5, 7, 3]] {
                for mut t in [[p[q[0]], p[q[1]], p[q[2]]], [p[q[0]], p[q[2]], p[q[3]]]] {
                    if (t[1] - t[0]).cross(t[2] - t[0]).dot(t[0] - centre) < 0. {
                        t.swap(1, 2);
                    }
                    out.push(t);
                }
            }
            true
        }
        kind => {
            let (Some(r), Some(a)) = (radius(poly), v(2)) else { return false };
            let b = if kind == 1 { Some(a) } else { v(8) };
            let Some(b) = b else { return false };
            round(a, b, r, kind == 4, out)
        }
    }
}
fn round(a: Vec3, b: Vec3, r: f32, cylinder: bool, out: &mut Vec<[Vec3; 3]>) -> bool {
    use std::f32::consts::{FRAC_PI_2, PI, TAU};
    let axis = if a == b { Vec3::Z } else { (b - a).normalize_or_zero() };
    if axis == Vec3::ZERO {
        return false;
    }
    let u = axis.any_orthonormal_vector();
    let w = axis.cross(u);
    let step = (1. - CHORD / r.max(CHORD * 2.)).acos();
    let around = ((PI / step).ceil() as usize).clamp(6, 256);
    let mut rings = vec![];
    if cylinder {
        rings.extend([(a, 0.), (a, r), (b, r), (b, 0.)]);
    } else {
        let up = (around / 4).max(2);
        for (end, from) in [(a, -FRAC_PI_2), (b, 0.)] {
            for k in 0..=up {
                let t = from + FRAC_PI_2 * k as f32 / up as f32;
                rings.push((end + axis * (t.sin() * r), t.cos().max(0.) * r));
            }
        }
    }
    let point = |(c, r): (Vec3, f32), i: usize| {
        let t = TAU * (i % around) as f32 / around as f32;
        c + (u * t.cos() + w * t.sin()) * r
    };
    for pair in rings.windows(2) {
        for i in 0..around {
            let q = [point(pair[0], i), point(pair[0], i + 1), point(pair[1], i + 1), point(pair[1], i)];
            for t in [[q[0], q[1], q[2]], [q[0], q[2], q[3]]] {
                if (t[1] - t[0]).cross(t[2] - t[0]).length_squared() > 1e-12 {
                    out.push(t);
                }
            }
        }
    }
    true
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub fn leaf(transform: Mat4, flags: [u32; 2], vertices: &[Vec3], polygons: &[([u8; 16], u32)]) -> Vec<u8> {
        let mut b = b"GSCOL001".to_vec();
        b.extend(1u32.to_le_bytes());
        for f in transform.to_cols_array() {
            b.extend(f.to_le_bytes());
        }
        for v in [flags[0], flags[1], vertices.len() as u32, polygons.len() as u32] {
            b.extend(v.to_le_bytes());
        }
        for f in vertices.iter().flat_map(|v| v.to_array()) {
            b.extend(f.to_le_bytes());
        }
        for (p, material) in polygons {
            b.extend(p);
            b.extend(material.to_le_bytes());
            b.extend(0u32.to_le_bytes());
        }
        b
    }
    pub fn triangle(a: u16, b: u16, c: u16) -> [u8; 16] {
        let mut p = [0; 16];
        p[4..6].copy_from_slice(&a.to_le_bytes());
        p[6..8].copy_from_slice(&b.to_le_bytes());
        p[8..10].copy_from_slice(&c.to_le_bytes());
        p
    }
    const ALL: Region = Region { min: Vec3::splat(-1e4), max: Vec3::splat(1e4) };

    /// Signed volume: positive only for a closed surface that faces outwards.
    fn volume(faces: &[Face]) -> f32 {
        faces.iter().map(|f| f.points[0].dot(f.points[1].cross(f.points[2])) / 6.).sum()
    }
    #[test]
    fn every_primitive_faces_outwards_and_keeps_its_size() {
        let mut box_ = [0u8; 16];
        box_[0] = 3;
        for (at, i) in [(4, 0u16), (6, 1), (8, 2), (10, 3)] {
            box_[at..at + 2].copy_from_slice(&i.to_le_bytes());
        }
        // Alternating corners of a 2 x 3 x 4 box.
        let v = [Vec3::ZERO, Vec3::new(2., 3., 0.), Vec3::new(2., 0., 4.), Vec3::new(0., 3., 4.)];
        let mut out = vec![];
        assert_eq!(Asset::decode(&leaf(Mat4::IDENTITY, [0; 2], &v, &[(box_, 1)])).unwrap().cook(Mat4::IDENTITY, ALL, &mut out), 0);
        assert_eq!(out.len(), 12);
        assert!((volume(&out) - 24.).abs() < 1e-3, "{}", volume(&out));

        let pi = std::f32::consts::PI;
        for (kind, expected) in [(1u8, 4. / 3. * pi), (2, 4. / 3. * pi + 5. * pi), (4, 5. * pi)] {
            let mut p = [0u8; 16];
            p[0] = kind;
            p[4..8].copy_from_slice(&1f32.to_le_bytes());
            p[8..10].copy_from_slice(&1u16.to_le_bytes());
            for m in [Mat4::IDENTITY, Mat4::from_scale(Vec3::new(-1., 1., 1.))] {
                let mut out = vec![];
                let asset = Asset::decode(&leaf(Mat4::IDENTITY, [0; 2], &[Vec3::ZERO, Vec3::Z * 5.], &[(p, 1)])).unwrap();
                assert_eq!(asset.cook(m, ALL, &mut out), 0);
                let got = volume(&out);
                assert!(got > expected * 0.85 && got <= expected, "kind {kind}: {got} of {expected}");
            }
        }
    }
    #[test]
    fn damaged_files_are_refused_at_every_length() {
        let good = leaf(Mat4::IDENTITY, [0; 2], &[Vec3::ZERO, Vec3::X, Vec3::Y], &[(triangle(0, 1, 2), 4)]);
        assert!(Asset::decode(&good).is_ok());
        for end in 0..good.len() {
            assert!(Asset::decode(&good[..end]).is_err());
        }
        let bad = leaf(Mat4::IDENTITY, [0; 2], &[Vec3::ZERO], &[(triangle(0, 1, 2), 4)]);
        assert_eq!(Asset::decode(&bad).unwrap().cook(Mat4::IDENTITY, ALL, &mut vec![]), 1, "a missing corner is counted");
    }
    #[test]
    fn bushes_are_not_solid_and_far_triangles_are_left_out() {
        let v = [Vec3::ZERO, Vec3::X, Vec3::Y];
        let bush = Asset::decode(&leaf(Mat4::IDENTITY, [FOLIAGE_ONLY, 0], &v, &[(triangle(0, 1, 2), 4)])).unwrap();
        let mut out = vec![];
        bush.cook(Mat4::IDENTITY, ALL, &mut out);
        assert!(out.is_empty());
        let ground = Asset::decode(&leaf(Mat4::from_translation(Vec3::X * 100.), [0; 2], &v, &[(triangle(0, 1, 2), 4)])).unwrap();
        ground.cook(Mat4::IDENTITY, Region { min: Vec3::ZERO, max: Vec3::splat(10.) }, &mut out);
        assert!(out.is_empty());
        ground.cook(Mat4::IDENTITY, ALL, &mut out);
        assert_eq!((out.len(), out[0].material), (1, 4));
    }
}
