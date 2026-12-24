# Issues found in tf_characters

Found while putting the library of [tf2007-characters](https://github.com/GreenLeesV3/tf2007-characters) into GTA V, at its first public
version (`54f2e4c`). What this mod needs differently is in `patches/port.patch` and, on top of it,
`patches/port-air.patch`, applied to a private copy by `scripts/Build.ps1`.

**[measured]** was run; **[inferred]** and **[guess]** are what they say.

## 1. `Build-Plugin.ps1 -Release` stops with "unexpected argument '-' found"

* Reproduce: `pwsh port\tools\Build-Plugin.ps1 -Release -Check`
* Cause (read from the script): `$profileArgs = if ($Release) { @('--release') }` becomes a plain string, and
  `@profileArgs` then passes it one character at a time.
* Fix idea: `[string[]]$profileArgs = if ($Release) { '--release' } else { @() }`
* Here: the same cargo command is run directly, into this project's `target\tf-capi`.

## 2. The process aborts when it ends with a session still open

* A small one. With the debug library, a program that returns from `main` after `tf_open` but without `tf_close` ends
  with `threads should not terminate unexpectedly`, then `thread local panicked on drop, aborting`, exit code 9.
  With `tf_close` first, it ends normally.
* Reproduce: open a character, advance a few frames, return from `main`.
* Here: the library lives on a worker thread that never ends and is never unloaded. A test ends the process that way.

## 3. Not a fault, worth a line in the header

* Texture and mesh ids stop working once their model is no longer drawn (`tf_texture_info` answers "not found").
  Read them in the frame in which the draw first appears.

## 4. A jump gathers speed without end

* Running (16 m/s) and jumping with the stick held, his speed across the ground climbs by about 30 m/s every second:
  55 m/s at landing, some 40 m in one leap **[measured with `tf-smooth`]**. Standing jumps are as recorded from the original (5.0 m high, 1.2 s).
* Where: `tf_core::traversal::air_step` adds the stick every tick and has no upper limit. Whether the original has one,
  or a limit elsewhere, was not looked up.
* Here: in the air the stick is only passed on while he is not faster than 18 m/s, and time in the air runs 1.25 times as fast (`jump` in config.ini).

## 5. `tf_set_world` stops the caller for 1-3 ms per 1,000 triangles

* 125,000 triangles took up to 330 ms. Most of it is sorting (`host::worlds`: shared edges and two grids; then one copy per user of the world).
* Fix idea: prepare the two worlds on another thread and only swap them in.
* Here: only the 1,000-20,000 triangles along his way are passed, 10-20 ms.

## 6. Every change of form stops the caller twice

* 0.12 s when the change starts, 0.08 s (car) or 0.17 s (robot) when the other form appears, every time, not only the first.
  With every core busy, as in GTA: 0.2-0.42 s **[measured with `Test-Plugin.ps1 -Plays ride,busy`; in the game 0.24-0.32 s]**.
* Where: `tf-bevy/src/character.rs`, `refresh` drops the old form's meshes, textures and materials, `spawn_model` makes the new one's from the file.
  Of that **[measured, optimised build]**: reading and unpacking `robot_pc.ghg` 29 ms, `mips::with_mips` 38 ms for the robot and 25 ms for the car
  (the transformer's shared textures come on top, not measured). Parsing is 1-2 ms. The rest was not taken apart.
* Fix idea: keep the bytes `GameSource::read` and `with_mips` return for the player's own family (robot, transformer, vehicle; a few MB).
  Better: keep the three models' assets and only swap what is drawn.
* Here: solved with `patches/port.patch` on a private copy: read files, unpacked textures and meshes are kept. The stop is 8-11 ms instead of 230-360 ms
  **[measured with `tf-smooth`]**. The port itself is unchanged; the patch can be taken over there if wanted. It also adds `tf_carry_vehicle`.

## 7. He changes only on the ground

* Not a fault: the port follows the original. The transform key is heard only while he stands or drives, not in a jump or a fall; and when he becomes
  a car off the ground, he holds the end of the change until the wheels touch down ("vehicleland"). This mod wants the change to finish in the air.
* Where: `tf-bevy/src/actor.rs`, the two tests on `state.phase` for the T key, and `waiting_to_land`.
* Here: `patches/port.patch` accepts the key in "jump", "fall" and "transform_land" and drops the wait. A car 0.9 s after the key, 7.5 m up in a jump;
  from 250 m robot, car and robot again before he lands **[measured with `tf-walk`]**.

## 8. A host cannot say what he aims at, or see his shots

* Not a fault: `lock.rs` aims through the original's crosshair (320, 133 of 640 x 480), only at the world, from a point past him. With a camera of the host's own
  the shots go elsewhere, and a target of the host's within about 25 m is missed unless it is locked.
* Repro: `tf-fight <dll> <cache dir> BumbleBee <parts.json> shots`, with the `set_aim` line taken out.
* Here: `patches/port.patch` adds `tf_set_aim`, `tf_take_shots` (slot, muzzle, direction, weapon) and `tf_heal`.
* His lock-on, his choice of whom to strike, where his shots go off, and the volume are the library's own business too. The patch adds `tf_set_focus`,
  `tf_take_blasts`, `tf_set_volume` and `tf_sounds`; with a solid aim a shot goes off there, and the engine is silent while the host drives.

## 9. He rolls on the spot, or stays "in the air" on the ground, while he fires

Seen in the game, then found with `tf-stuck <dll> <cache dir> <map> BumbleBee [first seed] [seeds]`: a minute of random running, jumping, firing and key taps at
each of eight wild places. Before, every run hung for up to 5.4 s; now 0.0 s in 15 of 15 **[measured]**. Four causes, all in the untouched library:

* **The dodge inside a strafe jump.** A movement key tapped twice while firing starts the dodge (`strafe_dodge_n`) also in the strafe jump and its fall.
  Dodge and landing then replace each other's clip without end, and the stick is ignored. Where: the strafe block in `tf-bevy/src/actor.rs`.
  Here: a dodge begins only on foot, and a jump ends one.
* **Wedged between steep faces he is never supported.** He hangs there, falling faster and faster on the spot, with the fall clip in a loop.
  Here: falling at 3 m/s and more but hardly moving for four ticks counts as standing (`hold_when_wedged`).
* **A refused strafe jump rolls all the same.** On bumpy ground the launch can be refused; the clip played for a second. Where: `tf-core/src/jump.rs`.
  Here: he stood when the key was pressed, so the launch counts; if it is refused, or he is down again before the clip ends, he lands at once.
* **In the air the stick adds speed against a rock without end** (46 m/s, standing still). Here: no more than he really moves, or 8 m/s.

## 10. A host cannot give him something to pick up

* Not a fault: he takes only the port's own props.
* Here: `patches/port.patch` adds `tf_set_offer` (what a grab press takes: a block, a pole or something small), `tf_load_held` (what he holds, and where his hands
  have it, seen from his feet and heading), `tf_take_released` (what he let go of, thrown or not) and `tf_lose_load`.
* Checked with `tf-fight <dll> <cache dir> BumbleBee <parts.json> grab` and `swing`.

## 11. A host cannot fly the jet itself

* Not a fault: `tf_carry_vehicle` was made for the ground car only and refused the air form.
* Here: `patches/port-air.patch` takes flyers too. While the host says every tick where the jet is, the flight model rests, its hull and its sphere are out of the world, and the
  engine is silent; four ticks without a word and it flies by itself again. `ground` is the position his state reports. Shot down, it falls by itself.
* Checked with `tf-fly <dll> <cache dir> <map> <parts.json>`: at 70 m/s he is at most 1.9 m off **[measured]**.

## 12. Nothing limits how fast he falls

* From a height no level of the original has, he gets faster without end and in the end passes through the ground between two ticks **[measured: a fall from 600 m]**.
* Here: 60 m/s at most, which he reaches after some 200 m; a rule of the host's, not the original's (`patches/port-air.patch`, `tf-bevy/src/actor.rs`).

## 13. A pole swung by a tall character passes over small targets

* Not a fault. Starscream's and Blackout's swing hits someone 1.8 m tall only some 11 m away; at 5 and 8 m it goes over them **[measured with `tf-fight ... swing`]**. BumbleBee's hits at all three.
* Fix idea: a rule that lets the swing count down to the ground. Here: left as it is.

## 14. Under a ceiling he hangs until his jump is used up

* A low roof stops him but not his speed: Starscream jumps 2.7 m, then stays at the ceiling for 0.8 s while the upward speed falls from 30 m/s to 0 **[measured with `tf-walk`,
  between houses at -1, -777]**. He comes down by himself. Whether the original does the same is not known.
* Fix idea: no more upward speed than he really moves, as already done for the sideways speed (9). Here: left as it is.
