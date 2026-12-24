//! GTA's static world near the player, as the library's triangles.
mod asset;
pub use asset::{Asset, Face, Region};

use crate::{abi, space};
use glam::{IVec2, Mat4, Vec3};
use serde::Deserialize;
use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

const CELL: f32 = 64.;
const CACHE_BYTES: usize = 192 * 1024 * 1024;
/// A map piece larger than this many cells is looked at for every region.
const LARGE: i64 = 1024;
/// Loose things smaller than this do not stop a robot of five metres; GTA's own physics keeps them.
const SMALL_OBJECT: f32 = 1.5;

#[derive(Deserialize)]
struct Placed {
    kind: String,
    asset: Option<String>,
    transform: [f32; 16],
    min: [f32; 3],
    max: [f32; 3],
    #[serde(default)]
    layer: u32,
    #[serde(default)]
    scripted: bool,
}
#[derive(Deserialize)]
struct Scene {
    schema: u32,
    assets: Vec<SceneAsset>,
    instances: usize,
}
#[derive(Deserialize)]
struct SceneAsset {
    id: String,
    file: String,
}
#[derive(Deserialize)]
struct Material {
    id: u8,
    name: String,
}
struct Instance {
    asset: u32,
    transform: Mat4,
    bounds: Region,
}
struct Cached {
    asset: Asset,
    bytes: usize,
    used: u64,
}
pub struct World {
    files: Vec<PathBuf>,
    instances: Vec<Instance>,
    cells: HashMap<IVec2, Vec<u32>>,
    large: Vec<u32>,
    surfaces: [Surface; 256],
    cache: HashMap<u32, Cached>,
    bytes: usize,
    clock: u64,
}
pub struct Patch {
    pub centre: Vec3,
    pub radius: f32,
    pub depth: f32,
    /// GTA axes.
    pub faces: Vec<Face>,
    /// Primitives that could not be read, and files that could not be opened.
    pub rejected: usize,
    pub ms: f32,
}

/// The piece of the world he can touch next: a box along his way. The library stops for as long as it takes to
/// sort every triangle in, so it gets no more than this.
#[derive(Clone, Copy, Debug)]
pub struct Reach {
    pub from: Vec3,
    /// Level and of length 1.
    pub along: Vec3,
    pub ahead: f32,
    /// Behind and to both sides.
    pub around: f32,
    pub down: f32,
    pub up: f32,
}
impl Reach {
    /// For somebody at `p` who moves at `v`; a car needs less of what is above and beside it.
    pub fn of(p: Vec3, v: Vec3, driving: bool) -> Self {
        let level = v.with_z(0.);
        let speed = level.length().min(80.);
        let around = if driving { 20. } else { 24. };
        Self {
            from: p,
            along: level.normalize_or(Vec3::Y),
            ahead: around + speed * 1.6,
            around,
            down: 14. + (-v.z).clamp(0., 80.) * 1.6,
            up: if driving { 14. } else { 20. } + v.z.clamp(0., 40.),
        }
    }
    fn local(&self, p: Vec3) -> Vec3 {
        let d = p - self.from;
        Vec3::new(d.dot(self.along), d.dot(Vec3::new(self.along.y, -self.along.x, 0.)), d.z)
    }
    pub fn middle(&self) -> Vec3 {
        self.from + self.along * (self.ahead - self.around) / 2.
    }
    fn keeps(&self, t: &[Vec3; 3]) -> bool {
        let t = t.map(|p| self.local(p));
        let (lo, hi) = (t[0].min(t[1]).min(t[2]), t[0].max(t[1]).max(t[2]));
        lo.cmple(Vec3::new(self.ahead, self.around, self.up)).all() && hi.cmpge(Vec3::new(-self.around, -self.around, -self.down)).all()
    }
    /// `p` is inside with this much to spare at every side.
    pub fn covers(&self, p: Vec3, spare: f32) -> bool {
        let l = self.local(p);
        l.x < self.ahead - spare && l.x > spare - self.around && l.y.abs() < self.around - spare && l.z < self.up - spare && l.z > spare - self.down
    }
}

/// What a GTA material is to the library.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Surface {
    Ground(u32),
    /// Built by people: a steep face of it can be climbed.
    Built,
}
fn surface(name: &str) -> Surface {
    use abi::terrain::*;
    let has = |list: &[&str]| list.iter().any(|w| name.contains(w));
    if has(&["TARMAC", "RUMBLE", "PAVEMENT", "PAVING", "COBBLE", "ROAD_SURFACE", "STUNT_RAMP"]) {
        // Steep faces of these are kerbs, ramps and walls of roads.
        Surface::Built
    } else if has(&["GRASS", "HAY", "BUSHES", "TWIGS", "LEAVES", "WOODCHIPS", "TREE_BARK"]) {
        Surface::Ground(GRASS)
    } else if name.starts_with("SAND_") || has(&["GRAVEL", "SNOW", "ICE"]) {
        Surface::Ground(SAND)
    } else if has(&["MUD", "MARSH", "SOIL", "CLAY", "DIRT", "ROCK", "PUDDLE"]) || name == "WATER" {
        Surface::Ground(MUD)
    } else {
        Surface::Built
    }
}
/// The upward part of a normal below which a face is a wall.
const WALL: f32 = 0.5;
fn class(s: Surface, normal_z: f32) -> u32 {
    match s {
        Surface::Ground(class) => class,
        Surface::Built if normal_z.abs() < WALL => abi::terrain::BUILDING,
        Surface::Built => abi::terrain::TARMAC,
    }
}

impl World {
    /// Reads the index of an export. Takes seconds: call it on a worker.
    pub fn open(root: &Path) -> Result<Self, String> {
        let read = |name: &str| fs::read(root.join(name)).map_err(|e| format!("{}: {e}", root.join(name).display()));
        let scene: Scene = serde_json::from_slice(&read("scene.json")?).map_err(|e| format!("scene.json: {e}"))?;
        if scene.schema != 1 {
            return Err("the map export has another version".into());
        }
        let mut index = HashMap::new();
        let mut files = vec![];
        for a in scene.assets {
            if a.file != format!("assets/{}.gcol", a.id) || !a.id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') {
                return Err("the map export names a file outside its folder".into());
            }
            index.insert(a.id, files.len() as u32);
            files.push(root.join(a.file));
        }
        let mut surfaces = [Surface::Built; 256];
        let materials: Vec<Material> = serde_json::from_slice(&read("materials.json")?).map_err(|e| format!("materials.json: {e}"))?;
        for m in materials {
            surfaces[m.id as usize] = surface(&m.name);
        }
        let mut this = Self {
            files,
            instances: vec![],
            cells: HashMap::new(),
            large: vec![],
            surfaces,
            cache: HashMap::new(),
            bytes: 0,
            clock: 0,
        };
        let mut lines = 0;
        let mut reader = BufReader::with_capacity(1 << 20, fs::File::open(root.join("instances.jsonl")).map_err(|e| e.to_string())?);
        let mut line = String::new();
        loop {
            line.clear();
            if reader.read_line(&mut line).map_err(|e| e.to_string())? == 0 {
                break;
            }
            lines += 1;
            let p: Placed = serde_json::from_str(&line).map_err(|e| format!("placement {lines}: {e}"))?;
            // Layers 1 and 2 repeat the same places for weapons (hi@) and materials (ma@); scripted pieces are variants.
            let Some(asset) = p.asset.filter(|_| !p.scripted && p.layer == 0) else { continue };
            let bounds = Region { min: p.min.into(), max: p.max.into() };
            let transform = Mat4::from_cols_array(&p.transform);
            if !(bounds.min.is_finite() && bounds.max.is_finite() && transform.is_finite()) || transform.determinant().abs() < 1e-9 {
                return Err(format!("placement {lines} is damaged"));
            }
            if p.kind == "object" && (bounds.max - bounds.min).max_element() < SMALL_OBJECT {
                continue;
            }
            let asset = *index.get(&asset).ok_or_else(|| format!("placement {lines} names an unknown asset"))?;
            this.insert(Instance { asset, transform, bounds });
        }
        if lines != scene.instances {
            return Err(format!("the map export is incomplete: {lines} of {} placements", scene.instances));
        }
        Ok(this)
    }
    fn insert(&mut self, i: Instance) {
        let id = self.instances.len() as u32;
        let (a, b) = (cell(i.bounds.min), cell(i.bounds.max));
        if i64::from(b.x - a.x + 1) * i64::from(b.y - a.y + 1) > LARGE {
            self.large.push(id);
        } else {
            for y in a.y..=b.y {
                for x in a.x..=b.x {
                    self.cells.entry(IVec2::new(x, y)).or_default().push(id);
                }
            }
        }
        self.instances.push(i);
    }
    pub fn placements(&self) -> usize {
        self.instances.len()
    }
    /// All static triangles within `radius` (a square column, `depth` down and 120 m up).
    pub fn patch(&mut self, centre: Vec3, radius: f32, depth: f32) -> Patch {
        let start = std::time::Instant::now();
        let region = Region { min: centre - Vec3::new(radius, radius, depth), max: centre + Vec3::new(radius, radius, 120.) };
        let (a, b) = (cell(region.min), cell(region.max));
        let mut ids: BTreeSet<u32> = self.large.iter().copied().collect();
        for y in a.y..=b.y {
            for x in a.x..=b.x {
                ids.extend(self.cells.get(&IVec2::new(x, y)).into_iter().flatten());
            }
        }
        let mut faces = vec![];
        let mut rejected = 0;
        for id in ids {
            let i = &self.instances[id as usize];
            if !region.intersects(i.bounds) {
                continue;
            }
            let (asset, transform) = (i.asset, i.transform);
            match self.asset(asset) {
                Ok(a) => rejected += a.cook(transform, region, &mut faces),
                Err(_) => rejected += 1,
            }
            self.trim();
        }
        Patch { centre, radius, depth, faces, rejected, ms: start.elapsed().as_secs_f32() * 1e3 }
    }
    fn asset(&mut self, id: u32) -> Result<&Asset, String> {
        self.clock += 1;
        if !self.cache.contains_key(&id) {
            let bytes = fs::read(&self.files[id as usize]).map_err(|e| e.to_string())?;
            let asset = Asset::decode(&bytes)?;
            self.bytes += bytes.len();
            self.cache.insert(id, Cached { asset, bytes: bytes.len(), used: 0 });
        }
        let c = self.cache.get_mut(&id).unwrap();
        c.used = self.clock;
        Ok(&c.asset)
    }
    fn trim(&mut self) {
        while self.bytes > CACHE_BYTES && self.cache.len() > 1 {
            let oldest = *self.cache.iter().min_by_key(|(_, c)| c.used).unwrap().0;
            self.bytes -= self.cache.remove(&oldest).unwrap().bytes;
        }
    }
    /// The library's triangles: its axes, moved so that `origin` (GTA) is its zero.
    pub fn triangles(&self, patch: &Patch, origin: Vec3) -> Vec<abi::Triangle> {
        self.triangles_in(patch, origin, |_| true)
    }
    pub fn reach(&self, patch: &Patch, origin: Vec3, reach: &Reach) -> Vec<abi::Triangle> {
        self.triangles_in(patch, origin, |t| reach.keeps(t))
    }
    fn triangles_in(&self, patch: &Patch, origin: Vec3, keep: impl Fn(&[Vec3; 3]) -> bool) -> Vec<abi::Triangle> {
        patch.faces.iter().filter(|f| keep(&f.points)).map(|f| {
            let n = (f.points[1] - f.points[0]).cross(f.points[2] - f.points[0]).normalize_or_zero();
            abi::Triangle {
                vertices: f.points.map(|p| space::to_tf(p - origin).to_array()),
                class: class(self.surfaces[f.material as usize], n.z),
            }
        }).collect()
    }
}
fn cell(p: Vec3) -> IVec2 {
    (p.truncate() / CELL).floor().as_ivec2()
}
impl Patch {
    /// The highest static surface under a point, no lower than `depth` below it.
    pub fn ground(&self, p: Vec3, depth: f32) -> Option<f32> {
        self.faces.iter().filter_map(|f| vertical(f.points, p.x, p.y)).filter(|z| *z <= p.z && *z >= p.z - depth).max_by(f32::total_cmp)
    }
}
impl Patch {
    /// Nothing solid within `radius` of an upright line of `height` that starts `step` above a floor point.
    pub fn room(&self, floor: Vec3, radius: f32, step: f32, height: f32) -> bool {
        let (lo, hi) = (floor + Vec3::new(-radius, -radius, step), floor + Vec3::new(radius, radius, height));
        !self.faces.iter().any(|f| {
            let [a, b, c] = f.points;
            if a.min(b).min(c).cmpgt(hi).any() || a.max(b).max(c).cmplt(lo).any() { return false }
            // Half a metre apart is much finer than his width.
            let steps = ((height - step) / 0.5).ceil().max(1.) as i32;
            (0..=steps).any(|k| {
                let p = floor + Vec3::Z * (step + (height - step) * k as f32 / steps as f32);
                let q = nearest(p, [a, b, c]);
                // Rounded sideways only: what is just below or above the line is floor and sky.
                (q.z - floor.z) > step && (q.z - floor.z) < height && p.distance(q) < radius
            })
        })
    }
    /// The nearest floor with room for him, within `reach`; the place itself if it has room.
    pub fn place_for(&self, floor: Vec3, radius: f32, height: f32, reach: f32) -> Option<Vec3> {
        let step = 0.8;
        let mut ring = 0.;
        while ring <= reach {
            let n = if ring == 0. { 1 } else { (ring * std::f32::consts::TAU / 1.5).ceil() as i32 };
            for k in 0..n {
                let a = k as f32 / n as f32 * std::f32::consts::TAU;
                let p = floor + Vec3::new(a.sin(), a.cos(), 0.) * ring;
                if let Some(z) = self.ground(p + Vec3::Z * 1.5, 4.) && self.room(p.with_z(z), radius, step, height) { return Some(p.with_z(z)) }
            }
            ring += 1.5;
        }
        None
    }
}
/// The point of a triangle nearest to `p` (Ericson, Real-Time Collision Detection, 5.1.5).
fn nearest(p: Vec3, [a, b, c]: [Vec3; 3]) -> Vec3 {
    let (ab, ac, ap) = (b - a, c - a, p - a);
    let (d1, d2) = (ab.dot(ap), ac.dot(ap));
    if d1 <= 0. && d2 <= 0. { return a }
    let bp = p - b;
    let (d3, d4) = (ab.dot(bp), ac.dot(bp));
    if d3 >= 0. && d4 <= d3 { return b }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0. && d1 >= 0. && d3 <= 0. { return a + ab * (d1 / (d1 - d3)) }
    let cp = p - c;
    let (d5, d6) = (ab.dot(cp), ac.dot(cp));
    if d6 >= 0. && d5 <= d6 { return c }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0. && d2 >= 0. && d6 <= 0. { return a + ac * (d2 / (d2 - d6)) }
    let va = d3 * d6 - d5 * d4;
    if va <= 0. && d4 >= d3 && d5 >= d6 { return b + (c - b) * ((d4 - d3) / ((d4 - d3) + (d5 - d6))) }
    let k = 1. / (va + vb + vc);
    a + ab * (vb * k) + ac * (vc * k)
}
/// Where the vertical line through (x, y) meets a triangle.
fn vertical([a, b, c]: [Vec3; 3], x: f32, y: f32) -> Option<f32> {
    let d = (b.y - c.y) * (a.x - c.x) + (c.x - b.x) * (a.y - c.y);
    if d.abs() < 1e-9 {
        return None;
    }
    let u = ((b.y - c.y) * (x - c.x) + (c.x - b.x) * (y - c.y)) / d;
    let v = ((c.y - a.y) * (x - c.x) + (a.x - c.x) * (y - c.y)) / d;
    let w = 1. - u - v;
    (u.min(v).min(w) >= -1e-4).then_some(u * a.z + v * b.z + w * c.z)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn his_reach_lies_along_his_way() {
        let r = Reach::of(Vec3::new(10., 0., 5.), Vec3::new(0., 40., 0.), true);
        assert!(r.covers(Vec3::new(10., 70., 5.), 5.) && !r.covers(Vec3::new(10., -30., 5.), 0.) && !r.covers(Vec3::new(40., 20., 5.), 0.));
        let at = |x: f32, y: f32| [Vec3::new(x, y, 0.), Vec3::new(x + 1., y, 0.), Vec3::new(x, y + 1., 0.)];
        assert!(r.keeps(&at(10., 80.)) && !r.keeps(&at(10., 100.)) && !r.keeps(&at(-20., 0.)));
        // A big one that reaches from side to side counts, though no corner is inside.
        assert!(r.keeps(&[Vec3::new(-500., 30., 5.), Vec3::new(500., 30., 5.), Vec3::new(0., 900., 5.)]));
        // The library looks deeper when he falls.
        assert!(Reach::of(Vec3::ZERO, Vec3::new(0., 0., -40.), false).covers(Vec3::Z * -70., 2.));
    }
    #[test]
    fn he_is_given_a_place_with_room() {
        let wall = |x: f32| [[Vec3::new(x, -50., 0.), Vec3::new(x, 50., 0.), Vec3::new(x, 50., 9.)], [Vec3::new(x, -50., 0.), Vec3::new(x, 50., 9.), Vec3::new(x, -50., 9.)]];
        let flat = |z: f32, r: f32| [[Vec3::new(-r, -r, z), Vec3::new(r, -r, z), Vec3::new(r, r, z)], [Vec3::new(-r, -r, z), Vec3::new(r, r, z), Vec3::new(-r, r, z)]];
        let patch = |t: Vec<[Vec3; 3]>| Patch { centre: Vec3::ZERO, radius: 50., depth: 60., faces: t.into_iter().map(|points| Face { points, material: 0 }).collect(), rejected: 0, ms: 0. };
        let open = patch(flat(0., 50.).to_vec());
        assert_eq!(open.place_for(Vec3::ZERO, 2.1, 6., 20.), Some(Vec3::ZERO));
        let beside = patch([flat(0., 50.), wall(1.)].concat());
        let p = beside.place_for(Vec3::ZERO, 2.1, 6., 20.).unwrap();
        assert!((p.x - 1.).abs() >= 2.1 && p.length() < 5., "{p}");
        // Under a roof of 6 by 6 metres, three metres up.
        let p = patch([flat(0., 50.), flat(3., 3.)].concat()).place_for(Vec3::ZERO, 2.1, 6., 20.).unwrap();
        assert!(p.x.abs().max(p.y.abs()) > 4., "{p}");
        assert_eq!(patch([flat(0., 50.), flat(3., 50.)].concat()).place_for(Vec3::ZERO, 2.1, 6., 20.), None);
    }
    use crate::abi::terrain::*;

    #[test]
    fn only_steep_faces_of_built_things_can_be_climbed() {
        let c = |name: &str, z| class(surface(name), z);
        assert_eq!(c("CONCRETE", 0.), BUILDING);
        assert_eq!(c("BRICK", 0.3), BUILDING);
        assert_eq!(c("GLASS_SHOOT_THROUGH", -0.2), BUILDING);
        assert_eq!(c("CONCRETE", 1.), TARMAC);
        assert_eq!(c("TARMAC", 0.99), TARMAC);
        assert_eq!(c("SANDSTONE_SOLID", 0.), BUILDING);
        assert_eq!(c("SAND_LOOSE", 0.1), SAND);
        assert_eq!(c("GRASS_LONG", 1.), GRASS);
        assert_eq!(c("ROCK", 0.), MUD, "cliffs are no buildings");
        assert_eq!(c("TREE_BARK", 0.), GRASS, "nor are trees");
        assert_eq!(c("BRICK_PAVEMENT", 1.), TARMAC);
    }
    #[test]
    fn a_small_export_is_read_and_answers_with_ground_in_both_axes() {
        let root = std::env::temp_dir().join(format!("tf-host-world-{}", std::process::id()));
        fs::create_dir_all(root.join("assets")).unwrap();
        let v = [Vec3::ZERO, Vec3::X * 9., Vec3::Y * 9.];
        fs::write(root.join("assets/a.gcol"), asset::tests::leaf(Mat4::IDENTITY, [0; 2], &v, &[(asset::tests::triangle(0, 1, 2), 4)])).unwrap();
        fs::write(root.join("materials.json"), r#"[{"id":4,"name":"TARMAC"}]"#).unwrap();
        fs::write(root.join("scene.json"), r#"{"schema":1,"assets":[{"id":"a","file":"assets/a.gcol"}],"instances":2}"#).unwrap();
        let at = Mat4::from_translation(Vec3::new(100., -200., 30.)).to_cols_array();
        let line = |layer: u32| serde_json::json!({"kind":"exterior","asset":"a","layer":layer,"transform":at,"min":[100.,-200.,30.],"max":[109.,-191.,30.]}).to_string();
        fs::write(root.join("instances.jsonl"), format!("{}\n{}\n", line(0), line(1))).unwrap();
        let mut w = World::open(&root).unwrap();
        assert_eq!(w.placements(), 1, "the copy for weapons is left out");
        let p = w.patch(Vec3::new(101., -199., 31.), 50., 60.);
        assert_eq!((p.faces.len(), p.rejected), (1, 0));
        assert_eq!(p.ground(Vec3::new(101., -199., 31.), 5.), Some(30.));
        assert_eq!(p.ground(Vec3::new(101., -199., 29.), 5.), None);
        let origin = Vec3::new(100., -200., 30.);
        let t = w.triangles(&p, origin)[0];
        let q = t.vertices.map(Vec3::from_array);
        assert_eq!(q[0], Vec3::ZERO);
        assert!((q[1] - q[0]).cross(q[2] - q[0]).y > 0., "still faces up");
        assert_eq!(t.class, TARMAC);
        fs::write(root.join("instances.jsonl"), line(0)).unwrap();
        assert!(World::open(&root).is_err(), "an incomplete export is refused");
        fs::remove_dir_all(root).unwrap();
    }
}
