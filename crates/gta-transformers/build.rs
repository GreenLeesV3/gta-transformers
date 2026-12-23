//! Native hashes and argument counts from a copy of alloc8or's database, and the ScriptHookV SDK. Where they are: the environment, else
//! `local.json` in the project's folder, else `vendor/` (see scripts/Paths.ps1).
use std::{env, fs, path::{Path, PathBuf}};

fn main() {
    println!("cargo:rerun-if-changed=../../local.json");
    let own: serde_json::Value = fs::read_to_string("../../local.json").map_or(serde_json::Value::Null, |t| serde_json::from_str(&t).expect("local.json"));
    let place = |var: &str, name: &str, usual: &str| {
        println!("cargo:rerun-if-env-changed={var}");
        env::var(var).ok().or_else(|| own[name].as_str().map(Into::into)).unwrap_or_else(|| usual.into())
    };
    let database = place("GTA_NATIVES", "natives", "../../vendor/gta5-nativedb-data/natives.json");
    let sdk = place("SHV_SDK", "sdk", "../../vendor/ScriptHookV_SDK");
    println!("cargo:rerun-if-changed={database}");
    for f in ["natives.txt", "src/shv.cpp", "src/fault_trace.cpp", "src/fault_trace.h"] { println!("cargo:rerun-if-changed={f}") }
    let db: serde_json::Value = serde_json::from_str(&fs::read_to_string(&database).unwrap_or_else(|e| panic!("{database}: {e}. scripts/Get-Tools.ps1 fetches it"))).unwrap();
    let (mut names, mut counts) = (String::new(), String::from("pub fn arity(hash: u64) -> Option<usize> { Some(match hash {\n"));
    for name in fs::read_to_string("natives.txt").unwrap().lines().filter(|l| !l.is_empty()) {
        let found: Vec<_> = db.as_object().unwrap().values().flat_map(|ns| ns.as_object().unwrap()).filter(|(_, n)| n["name"] == name).collect();
        assert_eq!(found.len(), 1, "native {name} is missing or double");
        names += &format!("pub const {name}: u64 = {};\n", found[0].0);
        counts += &format!("{name} => {},\n", found[0].1["params"].as_array().unwrap().len());
    }
    names += &counts;
    names += "_ => return None }) }\npub const ALL: &[(&str, u64)] = &[";
    for name in fs::read_to_string("natives.txt").unwrap().lines().filter(|l| !l.is_empty()) { names += &format!("(\"{name}\", {name}), ") }
    names += "];\n";
    fs::write(PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("natives.rs"), names).unwrap();
    if env::var_os("CARGO_FEATURE_ASI").is_some() {
        cc::Build::new().cpp(true).file("src/shv.cpp").file("src/fault_trace.cpp").include(Path::new(&sdk).join("inc")).compile("shv_glue");
        println!("cargo:rustc-link-search=native={}", Path::new(&sdk).join("lib").display());
        println!("cargo:rustc-link-lib=dylib=ScriptHookV");
    }
}
