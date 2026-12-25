# GTA Transformers

Press a key in the story mode of **GTA V Enhanced** and become **BumbleBee**, **Starscream** or **Blackout**. Run, jump, climb buildings, fight the police, throw cars,
transform in the middle of a leap, and drive or fly off as a real GTA car, fighter jet or helicopter.

They are the characters of *Transformers: The Game* (PC, 2007), with their own movement, animations, weapons and sounds, run inside GTA by the
[tf2007-characters](https://github.com/GreenLeesV3/tf2007-characters) library. As a vehicle each is one of GTA's own, with GTA's driving and
flying, and the robot wears that vehicle's pieces, textures and paint.

> **Story mode only, with BattlEye off. Never use it in GTA Online.**
>
> **No game content is included.** You need your own copies of both games. There is no ready-made download either: the mod is built on your PC from
> your own files.

## What works

| | |
|---|---|
| Walking, running, jumping, climbing, transforming on the ground and in the air | played in the game |
| A GTA car as his vehicle form, its pieces and paint on the robot | played in the game |
| Fists, gun and plasma that hurt people and cars; damage to him; police | played in the game; strengths are still guesses |
| Solid cars and people | played in the game |
| Picking up and throwing people, vehicles and things of the street | played in the game |
| A radio voice made of songs, and nobody at the wheel | played in the game |
| His own weapon effects and sounds | in, not yet judged in the game |
| Starscream: the robot, GTA's Raiju as his jet, its wings, fins and paint on him, changing in mid-air | played in the game |
| Blackout: the robot, GTA's Iron Mule as his helicopter, its cockpit, engines, blades and paint on him | played in the game; how his rotor changes is newer, tested outside the game only |
| An app on GTA's phone to choose who you are | tested outside the game only |
| Lock-on that prefers who is near or shoots at you | tested outside the game only |
| Other characters, shooting as a car | not yet |

Made and tested on one PC, with GTA V Enhanced 1.0.1158.16. Expect rough edges, and see [CHANGELOG](CHANGELOG.md).

## Install

You build it once, which takes a while; after that, updates are quick. The full walkthrough is **[docs/INSTALL.md](docs/INSTALL.md)**. In short, in
PowerShell 7:

```powershell
git clone https://github.com/GreenLeesV3/gta-transformers
cd gta-transformers
scripts/Get-Tools.ps1       # fetches the sources it builds on
scripts/Check-Setup.ps1     # says what is still missing, and how to get it
scripts/Export-World.ps1    # reads GTA's collision from your copy (about 2 GB)
scripts/Build.ps1           # builds the mod and converts the characters
scripts/Install.ps1         # adds the files to GTA's folder; changes none of the game's own
```

ScriptHookV you download yourself; `Check-Setup.ps1` tells you where it goes. To take everything out again: `scripts/Install.ps1 -Uninstall`.

## Play

Start Story Mode, stand outdoors on foot and press **F9**. F9 again turns you back. **F10** brings the next character. The app *Transformers* on your phone does both.

| Robot | Keyboard | Pad |
|---|---|---|
| Move, camera | WASD, mouse | sticks |
| Jump | Space | A |
| Hit | E | X |
| Gun, plasma | left, right mouse | RT, RB |
| Lock on, let go | middle mouse or F | LB |
| Block, grab | Shift, Q | LT, B |
| Transform | T | Y |

As a vehicle you have GTA's own controls; T or Y changes back. More in **[docs/PLAYING.md](docs/PLAYING.md)**: fighting, climbing, all settings, other cars.

## Documentation

| | |
|---|---|
| [INSTALL](docs/INSTALL.md) | what you need, step by step, updating, removing, help with errors |
| [PLAYING](docs/PLAYING.md) | controls, fighting, settings, choosing another car |
| [DESIGN](docs/DESIGN.md) | how it works inside, and what was measured |
| [VOICE](docs/VOICE.md) | his radio voice, and using your own lines |
| [LIBRARY-ISSUES](docs/LIBRARY-ISSUES.md) | what the character library needed changed for this |
| [CONTRIBUTING](CONTRIBUTING.md) | reporting problems, tests, rules |
| [THIRD-PARTY-NOTICES](THIRD-PARTY-NOTICES.md) | whose work this builds on |

## How it is built

| Folder | Contents |
|---|---|
| `crates/gta-transformers` | the plugin (ASI): player, camera, controls, fight, vehicle, phone |
| `crates/tf-host` | everything that needs no running game: the library's binding, GTA's collision, effects, test tools |
| `tools/part-pack` | C#: turns the characters' parts and GTA's vehicles into an add-on pack |
| `tools/world-export` | C#: reads GTA's collision map |
| `tools/stage` | a stand-in for GTA, to test the finished plugin without the game |
| `scripts` | setup, build, install, tests |
| `patches` | changes to the character library and to the pack loader |
| `voice` | his radio lines |

## Licence

The code is yours to use under either the [MIT](LICENSE-MIT) or the [Apache 2.0](LICENSE-APACHE) licence, at your choice;
`patches/RageOpenV.patch` is GPL-3.0, and the song excerpts in `voice/` belong to [their owners](THIRD-PARTY-NOTICES.md). That covers this project's code only and gives no rights to either game, its content or its trademarks.

This is an unofficial fan project, not affiliated with or endorsed by Rockstar Games, Take-Two, Hasbro, Activision, Traveller's Tales or Paramount.
