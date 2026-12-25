# Contributing

## Hard rules

* **Never post game content** in code, issues, pull requests or attachments: no files from either game, nothing converted from them, no decompiled
  code, no finished build. No links to places that offer the games.
* **Story mode only.** Nothing for GTA Online, and nothing to get around BattlEye or copy protection.

## Reporting a problem

Say what you did, what happened and what you expected, with your GTA version. Add what `scripts/Check-Setup.ps1` prints and the text of
`GtaTransformers/log.txt`. Look through the text first: it names folders on your PC.

## Changing the code

Tests that need neither game, only the list of script functions from `scripts/Get-Tools.ps1`:

```powershell
cargo test --workspace
```

With both games installed (not running) and the mod built:

| | |
|---|---|
| `scripts/Test-Plugin.ps1` | the finished plugin, the real library and the real map in a stand-in for GTA. `-Plays close,open,fight,air,phone` do not measure time |
| `scripts/Test-Plugin.ps1 -Plays ride,busy` | no hitches while changing form; let nothing else run |
| `scripts/Test-Install.ps1` | installing and removing in a pretend game folder |
| `target/release/tf-walk`, `tf-fight`, `tf-climb`, `tf-smooth`, `tf-stuck`, `tf-rotor` | him on GTA's collision, without GTA (`cargo build --release -p tf-host`) |
| `scripts/Publish-Check.ps1` | nothing private and no game file is about to be committed |

* A script function of GTA's that is new here goes into `crates/gta-transformers/natives.txt`, into the pretend GTA in `script_tests.rs` and into
  `tools/stage/stage.cpp`.
* A change to the character library goes into `patches/port-air.patch`, which follows `port.patch`; see [LIBRARY-ISSUES](docs/LIBRARY-ISSUES.md).
* Whatever happens, the player must never be left invisible, frozen or falling.
* Say how you know: measured, seen in the game, or a guess.

By contributing you agree that your work is offered under both licences, MIT and Apache 2.0.
