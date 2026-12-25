//! GTA Transformers: the player becomes a Transformer in GTA V's story mode.
#![cfg_attr(not(feature = "asi"), allow(dead_code))]
mod camera;
mod car;
mod config;
mod controls;
mod crowd;
mod fight;
mod grab;
mod natives;
mod phone;
mod radio;
mod script;
#[cfg(test)]
mod script_tests;
mod voice;

#[cfg(feature = "asi")]
mod plugin {
    use crate::{config::Config, controls::Windows, natives, radio::Radio, script::{Link, Model, Part, Pictures, Script}, voice::{self, Voice}};
    use std::cell::UnsafeCell;
    use std::fs;
    use std::io::Write;
    use std::panic::{AssertUnwindSafe, catch_unwind};
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU32, Ordering::Relaxed};
    use std::sync::{Mutex, OnceLock};
    use std::time::Instant;
    use tf_host::engine;

    static MODULE: AtomicPtr<std::ffi::c_void> = AtomicPtr::new(std::ptr::null_mut());
    static KEY: AtomicU32 = AtomicU32::new(0x78);
    static PRESSED: AtomicBool = AtomicBool::new(false);
    static NEXT_KEY: AtomicU32 = AtomicU32::new(0x79);
    static NEXT: AtomicBool = AtomicBool::new(false);
    static LOG: Mutex<Option<fs::File>> = Mutex::new(None);
    /// GTA may end the script without a word and start it again (loading another save); the engine must be found again then.
    struct Kept(UnsafeCell<Option<Link>>);
    // Only the script touches it, and GTA runs one script at a time.
    unsafe impl Sync for Kept {}
    static LINK: Kept = Kept(UnsafeCell::new(None));

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetModuleFileNameW(module: *mut std::ffi::c_void, out: *mut u16, size: u32) -> u32;
    }
    #[unsafe(no_mangle)]
    unsafe extern "system" fn DllMain(module: *mut std::ffi::c_void, reason: u32, _: *mut std::ffi::c_void) -> i32 {
        match reason {
            1 => {
                MODULE.store(module, Relaxed);
                unsafe { natives::shv_register(module) }
            }
            0 => unsafe { natives::shv_unregister(module) },
            _ => {}
        }
        1
    }
    #[unsafe(no_mangle)]
    extern "C" fn tf_key(key: u32) {
        if key == KEY.load(Relaxed) { PRESSED.store(true, Relaxed) }
        if key == NEXT_KEY.load(Relaxed) { NEXT.store(true, Relaxed) }
    }
    fn folder() -> PathBuf {
        let mut name = vec![0u16; 1024];
        let n = unsafe { GetModuleFileNameW(MODULE.load(Relaxed), name.as_mut_ptr(), 1024) } as usize;
        Path::new(&String::from_utf16_lossy(&name[..n])).with_file_name("GtaTransformers")
    }
    fn log(text: &str) {
        static START: OnceLock<Instant> = OnceLock::new();
        let t = START.get_or_init(Instant::now).elapsed().as_secs_f32();
        if let Ok(mut file) = LOG.lock() && let Some(f) = file.as_mut() {
            let _ = writeln!(f, "{t:9.2} {text}");
            let _ = f.flush();
        }
    }
    fn prepare(home: &Path) -> Result<(Config, Vec<Part>, usize), String> {
        let text = fs::read_to_string(home.join("config.ini")).map_err(|e| format!("config.ini: {e}"))?;
        let (config, wrong) = Config::read(&text);
        for w in wrong { log(&format!("config.ini: not understood: {w}")) }
        KEY.store(config.toggle, Relaxed);
        NEXT_KEY.store(config.next, Relaxed);
        let list = fs::read(home.join("parts.json")).map_err(|e| format!("parts.json: {e}"))?;
        let list: serde_json::Value = serde_json::from_slice(&list).map_err(|e| format!("parts.json: {e}"))?;
        // Everybody whose parts are in the pack, in its order.
        let names: Vec<String> = list["cars"].as_object().into_iter().flatten().map(|(n, _)| n.clone()).filter(|n| list[n].is_array()).collect();
        let first = names.iter().position(|n| n.eq_ignore_ascii_case(&config.character)).ok_or_else(|| format!("the parts pack has no {}", config.character))?;
        let texts = |v: &serde_json::Value| -> Vec<String> { v.as_array().into_iter().flatten().filter_map(|n| n.as_str().map(String::from)).collect() };
        let cast = names.into_iter().map(|name| {
            let mut look = config.clone();
            look.become_(&name);
            let models = list[&name].as_array().into_iter().flatten().filter_map(|p| Some(Model { name: p["name"].as_str()?.into(), count: p["count"].as_u64()? as usize })).collect();
            // The pieces on him were cut from one vehicle in one colour.
            let car = &list["cars"][&name];
            let mut offset = [0.; 2];
            if let Some(model) = car["model"].as_str() {
                let most = if look.body.flies { 9. } else { 1. };
                if model == look.car { offset = ["forward", "up"].map(|k| car[k].as_f64().filter(|v| v.abs() < most).unwrap_or(0.) as f32) }
                let same = |what: &str, is: [u8; 3]| car[what].as_array().is_some_and(|c| c.iter().filter_map(|v| v.as_u64()).eq(is.map(u64::from)));
                if model != look.car || !same("paint", look.paint) || !same("stripes", look.stripes) { log(&format!("config.ini names another vehicle or paint than the pieces on {name}: run Build.ps1 and Install.ps1 to change those too")) }
            }
            let effects = &list["effects"][&name];
            let pictures = texts(&effects["pictures"]);
            if pictures.is_empty() { log(&format!("the parts pack has no effects for {name}: his shots are not seen")) }
            Part { voice: voice_of(home, &config, &name), models, gone: texts(&car["gone"]), rotor: texts(&car["rotor"]), dictionary: effects["dictionary"].as_str().unwrap_or_default().into(), pictures, offset, name }
        }).collect();
        for f in ["scene.json", "instances.jsonl", "materials.json"] {
            if !Path::new(&config.map).join(f).is_file() { return Err(format!("the map folder in config.ini is not complete: {}/{f}", config.map)) }
        }
        if !home.join("tf_characters.dll").is_file() { return Err("tf_characters.dll is missing".into()) }
        Ok((config, cast, first))
    }
    /// Lines of his own are welcome, not needed.
    fn voice_of(home: &Path, config: &Config, name: &str) -> Option<Voice> {
        let folder = home.join("voice").join(name);
        if !config.voice || config.voice_volume <= 0. { return None }
        match fs::read_to_string(folder.join("manifest.json")) {
            Err(_) => { log(&format!("no voice pack for {name}: the player's own voice stays")); None }
            Ok(m) => match voice::lines(&folder, &m) {
                Ok(lines) => { log(&format!("{} lines for {name}'s radio voice", lines.len())); Some(Voice::new(lines, Box::new(Radio::new(config.voice_volume)))) }
                Err(why) => { log(&format!("the voice pack of {name} cannot be used: {why}")); None }
            },
        }
    }
    #[unsafe(no_mangle)]
    extern "C" fn tf_script_main() {
        let home = folder();
        if let Ok(mut l) = LOG.lock() && l.is_none() { *l = fs::File::create(home.join("log.txt")).ok() }
        std::panic::set_hook(Box::new(|p| log(&format!("PANIC {p}"))));
        log(concat!("GTA Transformers ", env!("CARGO_PKG_VERSION"), ": the script starts"));
        let n = natives::Natives::new();
        let ready = if unsafe { natives::shv_pin() } == 0 { Err("the plugin cannot be kept in memory".into()) } else { prepare(&home) };
        let (config, cast, first) = match ready {
            Ok(r) => r,
            Err(why) => {
                log(&why);
                loop {
                    if PRESSED.swap(false, Relaxed) { n.say(&format!("Transformers: {why}")) }
                    unsafe { natives::shv_wait() }
                }
            }
        };
        let kept = unsafe { &mut *LINK.0.get() };
        let link = kept.get_or_insert_with(|| Link::new(engine::spawn(engine::Settings {
            library: home.join("tf_characters.dll"),
            cache: home.join("cache"),
            map: config.map.clone().into(),
            // Who he is, he hears with the first job.
            character: config.character.clone(),
            models: vec![],
            gone: vec![],
            rotor: vec![],
            pictures: vec![],
            volume: if config.sound { config.volume } else { 0. },
            jump: config.jump,
        })));
        let mut script = Script::new(n, config, vec![], Pictures::new("", &[]), link, log);
        script.cast(cast, first);
        let start = Instant::now();
        PRESSED.store(false, Relaxed);
        NEXT.store(false, Relaxed);
        let mut failures = 0;
        loop {
            let toggled = PRESSED.swap(false, Relaxed);
            let next = NEXT.swap(false, Relaxed);
            let keys = Windows::now();
            if failures < 3 && catch_unwind(AssertUnwindSafe(|| {
                let now = start.elapsed().as_secs_f64();
                if next { script.next(now) }
                script.tick(now, &keys, toggled)
            })).is_err() {
                failures += 1;
                let _ = catch_unwind(AssertUnwindSafe(|| script.leave("Back to normal after a fault. See GtaTransformers/log.txt.")));
            }
            unsafe { natives::shv_wait() }
        }
    }
}
