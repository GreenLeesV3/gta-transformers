//! `tf_characters.dll` (contract 1.0), loaded at run time. One session per process, all calls from the
//! thread that loaded it: `Library` is not `Send`.
use std::ffi::{CString, c_char, c_void};
use std::marker::PhantomData;
use std::path::Path;

pub const MAGIC: u32 = 0x3143_4654;
pub const MAJOR: u32 = 1;
pub const TOO_SMALL: i32 = -5;
pub const NOT_FOUND: i32 = -6;
pub const FAULTED: i32 = -7;
/// What `tf_carry_vehicle` says when he is no car; its numbers are checked before.
const NOT_NOW: i32 = -1;

pub mod button {
    pub const L2: u32 = 0x0001;
    pub const R2: u32 = 0x0002;
    pub const L1: u32 = 0x0004;
    pub const R1: u32 = 0x0008;
    pub const TRANSFORM: u32 = 0x0010;
    pub const GRAB: u32 = 0x0020;
    pub const JUMP: u32 = 0x0040;
    pub const ATTACK: u32 = 0x0080;
    pub const SELECT: u32 = 0x0100;
    pub const L3: u32 = 0x0200;
    pub const R3: u32 = 0x0400;
    pub const START: u32 = 0x0800;
}
pub mod terrain {
    pub const TARMAC: u32 = 1;
    pub const GRASS: u32 = 2;
    pub const SAND: u32 = 3;
    pub const MUD: u32 = 4;
    pub const BUILDING: u32 = 5;
}
pub mod body {
    pub const ROBOT: u32 = 0;
    pub const TRANSFORMING: u32 = 1;
    pub const CAR: u32 = 2;
    pub const HELICOPTER: u32 = 3;
    pub const JET: u32 = 4;
}
pub mod flag {
    pub const DEAD: u32 = 1;
    pub const HOLDING: u32 = 2;
    pub const AIMING: u32 = 4;
    pub const LOCKED: u32 = 8;
}
pub mod blend {
    pub const OPAQUE: u32 = 0;
    pub const MASK: u32 = 1;
    pub const ALPHA: u32 = 2;
    pub const ADD: u32 = 3;
    pub const MULTIPLY: u32 = 4;
    pub const SUBTRACT: u32 = 5;
}

macro_rules! block {
    ($name:ident, $size:expr, { $($field:ident : $ty:ty),* $(,)? }) => {
        #[repr(C)]
        #[derive(Clone, Copy)]
        pub struct $name { $(pub $field: $ty),* }
        const _: () = assert!(size_of::<$name>() == $size);
        impl Default for $name {
            // Every block is plain numbers and byte text, for which all zeros is valid.
            fn default() -> Self { unsafe { std::mem::zeroed() } }
        }
    };
}
block!(Contract, 64, {
    magic: u32, major: u32, minor: u32, open_size: u32, input_size: u32, triangle_size: u32, target_size: u32,
    hit_size: u32, state_size: u32, camera_size: u32, draw_size: u32, vertex_size: u32, mesh_size: u32,
    texture_size: u32, bone_size: u32, units_per_metre: f32,
});
block!(Open, 96, { size: u32, flags: u32, tick_hz: f32, heading: f32, position: [f32; 3], reserved: u32, character: [u8; 64] });
block!(Input, 20, { buttons: u32, left: [f32; 2], right: [f32; 2] });
block!(Triangle, 40, { vertices: [[f32; 3]; 3], class: u32 });
block!(Target, 32, { id: u32, flags: u32, position: [f32; 3], radius: f32, half_height: f32, reserved: u32 });
block!(Hit, 84, { target: u32, kind: u32, damage: f32, point: [f32; 3], from: [f32; 3], impact: [u8; 48] });
block!(Shot, 76, { slot: u32, muzzle: [f32; 3], direction: [f32; 3], weapon: [u8; 48] });
block!(Blast, 20, { slot: u32, at: [f32; 3], radius: f32 });
block!(Load, 72, { id: u32, held: u32, grip: [f32; 16] });
block!(Released, 8, { id: u32, thrown: u32 });
block!(State, 264, {
    body: u32, native_state: u32, flags: u32, weapon_slot: u32, position: [f32; 3], centre: [f32; 3],
    rotation: [f32; 4], velocity: [f32; 3], aim: [f32; 3], health: f32, max_health: f32, nitro: f32,
    locked: u32, hits_taken: u32, reserved: u32, phase: [u8; 32], character: [u8; 64], model: [u8; 64],
});
block!(Camera, 32, { position: [f32; 3], rotation: [f32; 4], fov: f32 });
block!(Draw, 352, {
    id: u64, mesh: u32, mesh_revision: u32, first_matrix: u32, matrix_count: u32, flags: u32, blend: u32,
    cutoff: f32, cull: u32, textures: [u32; 5], reserved: u32, params: [[f32; 4]; 18],
});
block!(Vertex, 88, {
    position: [f32; 3], normal: [f32; 3], tangent: [f32; 4], uv: [f32; 2], color: [f32; 4], joints: [u16; 4],
    weights: [f32; 4],
});
block!(MeshInfo, 8, { vertex_count: u32, index_count: u32 });
block!(TextureInfo, 32, {
    width: u32, height: u32, layers: u32, mips: u32, dxgi_format: u32, byte_count: u32, address_u: u32,
    address_v: u32,
});
block!(Bone, 128, { parent: i32, matrix: [[f32; 4]; 4], name: [u8; 60] });

/// Text in a fixed block, up to its NUL.
pub fn text(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|b| *b == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).into_owned()
}
fn fixed<const N: usize>(s: &str) -> Result<[u8; N], Error> {
    let mut out = [0; N];
    if s.len() >= N || s.bytes().any(|b| b == 0) {
        return Err(Error { code: -1, text: format!("the name {s:?} does not fit") });
    }
    out[..s.len()].copy_from_slice(s.as_bytes());
    Ok(out)
}

#[derive(Debug, Clone)]
pub struct Error {
    pub code: i32,
    pub text: String,
}
impl Error {
    pub fn faulted(&self) -> bool {
        self.code == FAULTED
    }
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} (code {})", self.text, self.code)
    }
}
type Result<T, E = Error> = std::result::Result<T, E>;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryExW(name: *const u16, file: *mut c_void, flags: u32) -> *mut c_void;
    fn GetProcAddress(module: *mut c_void, name: *const c_char) -> *mut c_void;
    fn GetLastError() -> u32;
}

macro_rules! calls {
    ($($name:ident : fn($($arg:ty),*);)*) => {
        #[allow(non_snake_case)]
        struct Calls { $($name: unsafe extern "C" fn($($arg),*) -> i32),* }
        impl Calls {
            unsafe fn find(module: *mut c_void) -> Result<Self> {
                Ok(Self { $($name: {
                    let symbol = concat!("tf_", stringify!($name), "\0");
                    let p = unsafe { GetProcAddress(module, symbol.as_ptr().cast()) };
                    if p.is_null() {
                        return Err(Error { code: -1, text: format!("the library lacks {}", symbol.trim_end_matches('\0')) });
                    }
                    unsafe { std::mem::transmute::<*mut c_void, unsafe extern "C" fn($($arg),*) -> i32>(p) }
                }),* })
            }
        }
    };
}
calls! {
    contract: fn(*mut Contract);
    error: fn(*mut u8, u32);
    load: fn(*const c_char, *const c_char);
    character_name: fn(u32, *mut u8, u32);
    open: fn(*const Open);
    close: fn();
    set_world: fn(*const Triangle, u32);
    set_input: fn(*const Input);
    set_targets: fn(*const Target, u32);
    set_camera: fn(*const Camera);
    set_aim: fn(*const f32, u32);
    set_focus: fn(u32, *const f32, *const f32);
    take_blasts: fn(*mut Blast, u32);
    set_offer: fn(u32, u32, *const f32, f32);
    lose_load: fn();
    load_held: fn(*mut Load);
    take_released: fn(*mut Released, u32);
    set_volume: fn(f32);
    sounds: fn(*mut u8, u32);
    heal: fn(f32);
    take_shots: fn(*mut Shot, u32);
    teleport: fn(f32, f32, f32, f32);
    carry_vehicle: fn(*const f32, *const f32, *const f32);
    change_character: fn(*const c_char);
    damage_player: fn(*const c_char, f32, f32, f32);
    advance: fn(f32);
    state: fn(*mut State);
    camera: fn(*mut Camera);
    take_hits: fn(*mut Hit, u32);
    bones: fn(*mut Bone, u32);
    draw_counts: fn(*mut u32, *mut u32);
    draws: fn(*mut Draw, u32, *mut [f32; 16], u32);
    mesh_info: fn(u32, *mut MeshInfo);
    mesh: fn(u32, *mut Vertex, u32, *mut u32, u32);
    texture_info: fn(u32, *mut TextureInfo);
    texture: fn(u32, *mut u8, u32);
}

pub struct Library {
    c: Calls,
    /// Only newer libraries ask which of the host's own rules he follows; older ones follow them all.
    rules: Option<unsafe extern "C" fn(u32) -> i32>,
    _thread: PhantomData<*mut ()>,
}
fn c_text(s: &str) -> Result<CString> {
    CString::new(s).map_err(|_| Error { code: -1, text: "a NUL inside a text".into() })
}
impl Library {
    /// Loads the DLL and refuses one that does not match these blocks. It stays loaded: its own threads
    /// may outlive a session.
    pub fn load(dll: &Path) -> Result<Self> {
        use std::os::windows::ffi::OsStrExt;
        let wide: Vec<u16> = dll.as_os_str().encode_wide().chain([0]).collect();
        // 0x1100: this DLL's own folder and the system's, never the current one.
        let module = unsafe { LoadLibraryExW(wide.as_ptr(), std::ptr::null_mut(), 0x1100) };
        if module.is_null() {
            let code = unsafe { GetLastError() };
            return Err(Error { code: -1, text: format!("{} did not load (Windows error {code})", dll.display()) });
        }
        let this = Self {
            c: unsafe { Calls::find(module)? },
            rules: unsafe { std::mem::transmute::<*mut c_void, Option<unsafe extern "C" fn(u32) -> i32>>(GetProcAddress(module, c"tf_set_rules".as_ptr())) },
            _thread: PhantomData,
        };
        let mut c = Contract::default();
        this.check(unsafe { (this.c.contract)(&mut c) })?;
        let sizes = [
            (c.open_size, size_of::<Open>()),
            (c.input_size, size_of::<Input>()),
            (c.triangle_size, size_of::<Triangle>()),
            (c.target_size, size_of::<Target>()),
            (c.hit_size, size_of::<Hit>()),
            (c.state_size, size_of::<State>()),
            (c.camera_size, size_of::<Camera>()),
            (c.draw_size, size_of::<Draw>()),
            (c.vertex_size, size_of::<Vertex>()),
            (c.mesh_size, size_of::<MeshInfo>()),
            (c.texture_size, size_of::<TextureInfo>()),
            (c.bone_size, size_of::<Bone>()),
        ];
        if c.magic != MAGIC || c.major != MAJOR || c.units_per_metre != 1. || sizes.iter().any(|(a, b)| *a as usize != *b) {
            return Err(Error { code: -1, text: format!("the library's contract {}.{} does not match", c.major, c.minor) });
        }
        Ok(this)
    }
    fn check(&self, answer: i32) -> Result<i32> {
        if answer >= 0 {
            return Ok(answer);
        }
        let mut why = [0u8; 1024];
        unsafe { (self.c.error)(why.as_mut_ptr(), why.len() as u32) };
        Err(Error { code: answer, text: text(&why) })
    }
    /// Finds and checks the player's own Transformers install; the names of all definitions.
    pub fn open_game(&self, install: Option<&str>, cache: &str) -> Result<Vec<String>> {
        let install = install.map(c_text).transpose()?;
        let cache = c_text(cache)?;
        let count = self.check(unsafe { (self.c.load)(install.as_ref().map_or(std::ptr::null(), |s| s.as_ptr()), cache.as_ptr()) })?;
        (0..count as u32)
            .map(|i| {
                let mut name = [0u8; 128];
                self.check(unsafe { (self.c.character_name)(i, name.as_mut_ptr(), name.len() as u32) })?;
                Ok(text(&name))
            })
            .collect()
    }
    pub fn open(&self, character: &str, position: [f32; 3], heading: f32, sound: bool) -> Result<()> {
        let open = Open {
            size: size_of::<Open>() as u32,
            flags: u32::from(sound),
            heading,
            position,
            character: fixed(character)?,
            ..Default::default()
        };
        self.check(unsafe { (self.c.open)(&open) })?;
        // 1: he gets loose where he is stuck. 2: he changes his form in the air too.
        if let Some(rules) = self.rules { self.check(unsafe { rules(3) })?; }
        Ok(())
    }
    pub fn close(&self) -> Result<()> {
        self.check(unsafe { (self.c.close)() }).map(drop)
    }
    pub fn set_world(&self, triangles: &[Triangle]) -> Result<()> {
        self.check(unsafe { (self.c.set_world)(triangles.as_ptr(), triangles.len() as u32) }).map(drop)
    }
    pub fn set_input(&self, input: &Input) -> Result<()> {
        self.check(unsafe { (self.c.set_input)(input) }).map(drop)
    }
    pub fn set_targets(&self, targets: &[Target]) -> Result<()> {
        self.check(unsafe { (self.c.set_targets)(targets.as_ptr(), targets.len() as u32) }).map(drop)
    }
    pub fn set_camera(&self, camera: Option<&Camera>) -> Result<()> {
        self.check(unsafe { (self.c.set_camera)(camera.map_or(std::ptr::null(), |c| c)) }).map(drop)
    }
    /// What GTA's crosshair is on, and whether shots at it end there.
    pub fn set_aim(&self, point: Option<[f32; 3]>, solid: bool) -> Result<()> {
        self.check(unsafe { (self.c.set_aim)(point.as_ref().map_or(std::ptr::null(), |p| p.as_ptr()), u32::from(solid)) }).map(drop)
    }
    /// Whom he keeps his aim on, and whom his blows go for. From then on the original's own lock-on is off.
    pub fn set_focus(&self, lock: Option<[f32; 3]>, strike: Option<[f32; 3]>) -> Result<()> {
        let at = |p: &Option<[f32; 3]>| p.as_ref().map_or(std::ptr::null(), |p| p.as_ptr());
        self.check(unsafe { (self.c.set_focus)(1, at(&lock), at(&strike)) }).map(drop)
    }
    pub fn take_blasts(&self) -> Result<Vec<Blast>> {
        let mut out = [Blast::default(); 32];
        let n = self.check(unsafe { (self.c.take_blasts)(out.as_mut_ptr(), out.len() as u32) })?;
        Ok(out[..n as usize].to_vec())
    }
    /// What he takes at the next grab press: 1 a block, 2 a pole, 3 something small; its number, place and half its greatest length.
    pub fn set_offer(&self, offer: Option<(u32, u32, [f32; 3], f32)>) -> Result<()> {
        let (kind, id, at, half) = offer.unwrap_or_default();
        self.check(unsafe { (self.c.set_offer)(kind, id, at.as_ptr(), half) }).map(drop)
    }
    pub fn lose_load(&self) -> Result<()> { self.check(unsafe { (self.c.lose_load)() }).map(drop) }
    /// What he has in his hands, and where they hold it, seen from his feet and heading.
    pub fn load_held(&self) -> Result<Option<(u32, Option<[f32; 16]>)>> {
        let mut l = Load::default();
        self.check(unsafe { (self.c.load_held)(&mut l) })?;
        Ok((l.held > 0).then_some((l.id, (l.held == 2).then_some(l.grip))))
    }
    /// What he let go of, and whether he threw it.
    pub fn take_released(&self) -> Result<Vec<(u32, bool)>> {
        let mut out = [Released::default(); 8];
        let n = self.check(unsafe { (self.c.take_released)(out.as_mut_ptr(), out.len() as u32) })?;
        Ok(out[..n as usize].iter().map(|r| (r.id, r.thrown != 0)).collect())
    }
    /// 0 to 1. At 0 nothing new begins to sound.
    pub fn set_volume(&self, volume: f32) -> Result<()> {
        self.check(unsafe { (self.c.set_volume)(volume) }).map(drop)
    }
    /// What was to be heard so far, as JSON.
    pub fn sounds(&self) -> Result<String> {
        let mut out = vec![0u8; 1 << 20];
        self.check(unsafe { (self.c.sounds)(out.as_mut_ptr(), out.len() as u32) })?;
        Ok(text(&out))
    }
    pub fn heal(&self, amount: f32) -> Result<()> {
        self.check(unsafe { (self.c.heal)(amount) }).map(drop)
    }
    pub fn take_shots(&self) -> Result<Vec<Shot>> {
        let mut out = [Shot::default(); 16];
        let n = self.check(unsafe { (self.c.take_shots)(out.as_mut_ptr(), out.len() as u32) })?;
        Ok(out[..n as usize].to_vec())
    }
    pub fn teleport(&self, p: [f32; 3], heading: f32) -> Result<()> {
        self.check(unsafe { (self.c.teleport)(p[0], p[1], p[2], heading) }).map(drop)
    }
    /// His ground car at a place, turn and speed of ours (our own addition: patches/port.patch). False when he is not a car.
    pub fn carry_vehicle(&self, ground: [f32; 3], rotation: [f32; 4], velocity: [f32; 3]) -> Result<bool> {
        let answer = unsafe { (self.c.carry_vehicle)(ground.as_ptr(), rotation.as_ptr(), velocity.as_ptr()) };
        if answer == NOT_NOW { return Ok(false) }
        self.check(answer).map(|_| true)
    }
    pub fn change_character(&self, name: &str) -> Result<()> {
        let name = c_text(name)?;
        self.check(unsafe { (self.c.change_character)(name.as_ptr()) }).map(drop)
    }
    pub fn damage_player(&self, impact: &str, from: [f32; 3]) -> Result<()> {
        let impact = c_text(impact)?;
        self.check(unsafe { (self.c.damage_player)(impact.as_ptr(), from[0], from[1], from[2]) }).map(drop)
    }
    /// One host frame; the simulation ticks that ran.
    pub fn advance(&self, dt: f32) -> Result<i32> {
        self.check(unsafe { (self.c.advance)(dt) })
    }
    pub fn state(&self) -> Result<State> {
        let mut s = State::default();
        self.check(unsafe { (self.c.state)(&mut s) })?;
        Ok(s)
    }
    pub fn camera(&self) -> Result<Camera> {
        let mut c = Camera::default();
        self.check(unsafe { (self.c.camera)(&mut c) })?;
        Ok(c)
    }
    pub fn take_hits(&self) -> Result<Vec<Hit>> {
        let mut hits = vec![Hit::default(); 256];
        let n = self.check(unsafe { (self.c.take_hits)(hits.as_mut_ptr(), hits.len() as u32) })?;
        hits.truncate(n as usize);
        Ok(hits)
    }
    pub fn bones(&self) -> Result<Vec<Bone>> {
        let n = self.check(unsafe { (self.c.bones)(std::ptr::null_mut(), 0) })?;
        let mut out = vec![Bone::default(); n as usize];
        let n = self.check(unsafe { (self.c.bones)(out.as_mut_ptr(), out.len() as u32) })?;
        out.truncate(n as usize);
        Ok(out)
    }
    /// Everything visible this frame, into the caller's buffers.
    pub fn draws(&self, draws: &mut Vec<Draw>, matrices: &mut Vec<[f32; 16]>) -> Result<()> {
        let (mut d, mut m) = (0, 0);
        self.check(unsafe { (self.c.draw_counts)(&mut d, &mut m) })?;
        draws.resize(d as usize, Draw::default());
        matrices.resize(m as usize, [0.; 16]);
        self.check(unsafe { (self.c.draws)(draws.as_mut_ptr(), d, matrices.as_mut_ptr(), m) }).map(drop)
    }
    pub fn mesh(&self, id: u32) -> Result<(Vec<Vertex>, Vec<u32>)> {
        let mut info = MeshInfo::default();
        self.check(unsafe { (self.c.mesh_info)(id, &mut info) })?;
        let mut v = vec![Vertex::default(); info.vertex_count as usize];
        let mut i = vec![0; info.index_count as usize];
        self.check(unsafe { (self.c.mesh)(id, v.as_mut_ptr(), info.vertex_count, i.as_mut_ptr(), info.index_count) })?;
        Ok((v, i))
    }
    pub fn texture_info(&self, id: u32) -> Result<TextureInfo> {
        let mut info = TextureInfo::default();
        self.check(unsafe { (self.c.texture_info)(id, &mut info) })?;
        Ok(info)
    }
    pub fn texture(&self, id: u32) -> Result<(TextureInfo, Vec<u8>)> {
        let info = self.texture_info(id)?;
        let mut bytes = vec![0; info.byte_count as usize];
        self.check(unsafe { (self.c.texture)(id, bytes.as_mut_ptr(), info.byte_count) })?;
        Ok((info, bytes))
    }
}

/// Windows gives this thread its turn a little before others: a game that uses every core would make him late.
pub fn before_others() {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentThread() -> *mut std::ffi::c_void;
        fn SetThreadPriority(thread: *mut std::ffi::c_void, priority: i32) -> i32;
    }
    // Above normal. If Windows refuses, everything works as before.
    unsafe { SetThreadPriority(GetCurrentThread(), 1) };
}
