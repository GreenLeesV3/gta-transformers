# Notices

This project's own code is under MIT or Apache 2.0, at your choice (`LICENSE-MIT`, `LICENSE-APACHE`). One file is not:
`patches/RageOpenV.patch` changes a GPL-3.0 program and is itself under GPL-3.0.

## From the author's earlier project, `gta-skate-bridge`

* `crates/gta-transformers/src/shv.cpp`, `fault_trace.cpp`, `fault_trace.h`: the ScriptHookV glue and the crash record.
* `crates/gta-transformers/src/natives.rs`, `build.rs`: the checked calls to GTA's script functions, rewritten on the same idea.
* `crates/tf-host/src/world/`, `tools/world-export/`: the collision export and its reader.
* `tools/part-pack/`: grew out of its board pack tool.

Only the author's own code was taken, none of that project's third-party parts.

## Needed to build or run, not included here

| | By | Licence and how it is used |
|---|---|---|
| [ScriptHookV and its SDK](http://www.dev-c.com/gtav/scripthookv/) | Alexander Blade | its own terms, no redistribution; you download it yourself |
| [RageOpenV](https://github.com/Chiheb-Bacha/RageOpenV) | martonp96, Chiheb-Bacha | GPL-3.0; built on your PC from source. Its authors ask not to pass on built copies |
| [CodeWalker](https://github.com/dexyfex/CodeWalker) | dexyfex | its own terms ("educational purposes only"); the two C# tools reference its Core library |
| [gta5-nativedb-data](https://github.com/alloc8or/gta5-nativedb-data) | alloc8or | names, hashes and argument counts are read while building |
| [tf2007-characters](https://github.com/GreenLeesV3/tf2007-characters) | GreenLeesV3 | MIT or Apache 2.0; `patches/port.patch` is a change to it |
| Rust crates | see `Cargo.lock` | their own licences, mostly MIT or Apache 2.0 |

Optional and separate: [All MP Vehicles in SP](https://github.com/sruckstar/gta5-all-mp-vehicles-in-sp) (andre500, GPL-3.0) and
[ScriptHookVDotNet Enhanced](https://github.com/Chiheb-Bacha/ScriptHookVDotNetEnhanced) (zlib). `scripts/Vehicles-Mod.ps1` can put in copies you
downloaded and take them out again. No code of theirs is used.

**Do not share a finished build.** It contains parts converted from both games, and loaders whose authors do not allow passing them on.

## Games

You need your own copies of Grand Theft Auto V Enhanced and Transformers: The Game (PC, 2007). Nothing from either is in this repository;
everything converted from them is made on your PC and stays there. The names and characters belong to their owners. This is an unofficial fan
project, not affiliated with or endorsed by Rockstar Games, Take-Two, Hasbro, Activision, Traveller's Tales or Paramount.
