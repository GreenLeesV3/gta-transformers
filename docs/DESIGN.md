# Design

How a Transformer becomes the player in GTA V Enhanced's story mode, and why it is done this way.

**[measured]** was run or read on the author's PC, **[source]** is what a page says, **[inferred]** and **[guess]** are what they say. "In the game" means
played by the author. The notes on the early tests are kept because they explain odd-looking code.

Story mode only, BattlEye off, never GTA Online.

## Shape

```
GTA5_Enhanced.exe
  ScriptHookV ── gta-transformers.asi
     script fiber: every GTA native. Input, camera, hidden player, part objects, safe return
        │ bounded queues, an epoch number per switch
     library worker: the only thread that touches tf_characters.dll. World patches, input, advance, draws
  RageOpenV ── reads mods/ : one open dlc.rpf with the character's converted parts
```

* `crates/tf-host`: the C contract, the axis conversion and GTA's collision. No game needed, so it is tested outside it.
* `crates/gta-transformers`: the ASI. Its natives go through one trait, so the whole state machine runs against a fake game.
* `tools/part-pack`: C# on CodeWalker.Core. Turns the exported parts into GTA models.
* The worker never exits and the library is never unloaded (see LIBRARY-ISSUES 2).

## How he is drawn

**Decision: Route A, as rigid parts.** Every solid mesh becomes one small GTA model, and each frame an object per
part is put where the library's matrix says, with ordinary natives.

Evidence from `tf-probe` and `tf-probe2` on BumbleBee **[measured]**:

* Robot: 124-134 draws, about 116 solid and lasting. Car: 12-13, 7 solid. Transformation: up to 217, about 206 solid.
* The solid meshes have one matrix each. Three are marked skinned; two of those have one joint, the third has two joints and 46 mixed triangles.
* Standing, every matrix has scale 1. Running 0.94-1.00. During the change some go from 0 to 1 (parts appearing).
* An earlier mod of the author drew this way on 1.0.1158.13, lit and shadowed by GTA **[measured there]**.

| What | How |
|---|---|
| Robot, car, transformation, weapons | rigid part objects; all three model sets are in the pack |
| Scale near 0 | the part is hidden |
| Other scale and shear | nearest rotation, scale dropped. Check: how it looks in the game **[guess: fine]** |
| Shots, fire, smoke, trails | textured triangles, see [The fight](#the-fight) |

Route B (drawing into GTA's D3D12 frame) stays the fallback. It needs hooks on the swap chain and GTA's depth,
which break with updates, and ScriptHookV's Present callback gave no samples on Enhanced **[measured in an earlier mod]**.

Checked outside the game **[measured]**: `tf-view` places the exported parts exactly as the game objects will be. Robot,
change and car all look right. During the change up to 87 parts are more than 5 cm off because scale is dropped, and
nothing visibly tears. Wheels arrive about 2 seconds after the first change (the library reads them in the background).

## Tested outside the game **[measured]**

* On GTA's real collision (`tf-walk`): stands, jumps, lands, runs, transforms, drives and changes back at Legion Square, the
  airport, Vespucci beach, Sandy Shores and Paleto Bay. One drive at Sandy Shores failed: he changed on top of an obstacle and
  the car could not get off it; changing back worked.
* He appears at the nearest place with room for him (2.1 m to each side, 6 m high, at most 25 m away). Without that he was stuck
  under a low roof in Paleto Bay.
* Climbing: 6 of 6 walls that are flat for 2.2 m to both sides. Narrower or stepped walls do not catch him: the original
  probes his whole width.
* World (first version): 110 m around him, new piece every 35 m, 20,000-138,000 triangles. A frame takes 3-4 ms; a new piece or a first change up to 0.2-0.3 s, on
  the worker, so the game keeps running and he stands still for that moment.
* The finished plugin with a stand-in ScriptHookV (`scripts/Test-Plugin.ps1`): on, off, on, off, and quitting while he is active.

**First test in the game.** ScriptHookV's July 2026 build and RageOpenV both work on 1.0.1158.16 **[measured: their logs]**. Seen: stutter in him, a floaty jump.

| Found | Cause | Now |
|---|---|---|
| He trembles | the library's position moves 30 times a second, its drawing every frame; the camera followed the position | one smooth position for all; unevenness 200 % -> 0-3 % |
| He stops for up to 0.33 s | the library sorts every triangle it is given, 125,000 at a time | only what lies along his way, 1,000-20,000: 10-20 ms |
| Late frames show | the script waited, and he stood still | asked for one frame ahead; carried on by his own movement when late |
| Floaty jump | the port lets a jump gather speed without end (LIBRARY-ISSUES 4) | speed in the air held at 17-18 m/s, air time 1.25 times as fast |
| Still there | the library loads the other form at every change, 0.12 and 0.08 s | partly hidden (LIBRARY-ISSUES 6) |

**Second test in the game.** A few hitches when fast and when changing; sometimes "a cutscene is playing" without one, and the player stood frozen.

| Found | Cause | Now |
|---|---|---|
| Thrown out by a cutscene that is not there | `IS_CUTSCENE_ACTIVE` was asked. That it also means "loaded, near a mission" is **[inferred]**; the log will say | `IS_CUTSCENE_PLAYING` |
| Player frozen | our own `TASK_STAND_STILL` was not taken back when GTA was thought to be in a cutscene, a switch, a dark screen, or he had died **[read in our code]** | always taken back; at once, or by `look_after` when GTA is done |
| Hitches when changing | the library stops for 0.2-0.4 s (LIBRARY-ISSUES 6) | it runs ahead of the picture before a change: 0 late frames with all cores busy **[measured on the stage]** |
| Hitches when fast | new map pieces, 10-20 ms and more under load; the camera jumped in for every post it passed **[inferred]** | a small lead that follows the library's real stops; the camera ignores what is gone within 0.12 s |

Every hitch is now written to `log.txt` with its cause: the library, or the game itself.

## A real GTA car as his vehicle form

The idea: the GTA vehicle closest to each Transformer is the vehicle mode, GTA's own driving is used,
and the robot wears that vehicle's textures so both forms belong together.

* **Change to car.** The library plays its transformation. At its end the GTA car appears at the same place, heading
  and speed, the hidden player is put in the driving seat, and GTA has the controls and camera.
* **While driving.** The library stays in its vehicle state and is only teleported along, so changing back starts from the right place.
* **Change back.** Needs room for the robot. The library transforms at the car's position; the car is removed only when his parts are drawn.
* **Which car.** `phoenix`, chosen by eye from side-by-side pictures. His own car is a second-generation Camaro, 1.90 x 4.88 x 1.29 m; the phoenix
  is 1.88 x 5.06 m **[measured]**. `car`, `paint` and `stripes` in `config.ini`.
* **Look.** `tools/part-pack` takes the car apart (`Cars.cs`) and puts it on him (`Kit.cs`), following `kits/BumbleBee.json`:
  * At the end of the change to a car, his transformation model is 64 panels standing together as the Camaro. GTA's car is laid over it,
    wheelbase on wheelbase, and every triangle goes to the panel it lies on. So GTA's car is what folds up and unfolds.
  * On the robot: its doors with windows, handles and mirrors for his door wings (5.8 cm off on average), its front fenders for the
    lower side panels (7.8 cm), its wheels for all of his, its boot lid and spoiler on his back. The survey (`KIT_SURVEY`) found no other
    part of him that a panel of this car follows closely, so chest, head, arms and legs keep their shape.
  * His yellow becomes the car's paint; scratches and shadows stay as light and dark. Greys, blacks and relief stay his.
  * The two cars' middles differ by 0.108 m; the pack tells the plugin, so GTA's car appears where the panels closed **[measured]**.
  * GTA's nearest model of the car is used, with everything on it: the wide stripes (the car's second colour), badges laid
    over the paint, the plate written with GTA's own plate font, lamps without their glass so that they show, brakes behind the wheels.
  * GTA picks colours, extras, wheel colour and plate by chance; the plugin sets all of them to what the pieces were made from. Black windows, on both.
  * The number plate on his pelvis is the car's (`plates` in the kit).
* **In the air** he changes too, both ways, and keeps his speed and his fall (LIBRARY-ISSUES 7).
* **Online-only cars.** Their models are already in everyone's game files. Story mode can remove such a car, so
  the car is marked as a mission entity and guarded; if it still disappears, he returns to robot form, never to nothing.

## Starscream, and a plane

* **Which plane.** `raiju`, chosen from side-by-side pictures of GTA's jets: two tail fins, two nozzles and the cut of the wings are the F-22's.
* **As with the car,** GTA's plane flies and the library is carried along (`tf_carry_vehicle`, LIBRARY-ISSUES 11). It takes over in the air, with at least 55 m/s **[guessed]**.
  The Raiju's middle and his jet's differ by 2.31 m along and 0.70 m up; the pack says so **[measured]**.
* **Look** (`kits/Starscream.json`): the plane's skin goes to the panels that fold; on the robot its wings, fins and nozzles take the place of his own. `ways` in a
  kit says how a piece of the plane is turned to lie on him, `straight` keeps round nozzles round.
* **Coming down.** He falls 600 m in 10 s at no more than 60 m/s, lands on the street, and can be the jet again on the way **[measured with `tf-fly`]**.
* **Before he is seen** he changes, drives or flies, and fires once, so that everything is read. That happens over an empty field, not on the map: between houses the jet hit
  one in 4 of 48 starts, and he did not come **[seen in the game, measured with `tf-start`; now 0 of 48]**.
* **Two in one pack.** Every character has his own models, pictures and measures (`tf-host/src/body.rs`: height, width, reach, where his shots begin). The library holds one
  session at a time, so F10 closes one and opens the other.
* **Not solved:** a post he swings passes over people nearer than about 11 m. The swing is the original's, for enemies of his own size.

## Blackout, and a helicopter

* **Which one.** `cargobob5`, the Buckingham DH-7 Iron Mule, the user's choice: it is the CH-53's shape, and his own is an MH-53. 25.8 m long, his 26.0 **[measured]**.
  Its middle and his helicopter's differ by 1.80 m along and 1.12 m up; the pack says so **[measured]**.
* **It hovers** (`hovers` in `body.rs`). It takes over with its blades at full speed and whatever speed he had; none is given to it. Its wheels come out below 9 m above the ground
  and go in above 14 m **[guessed]**. Landed it stands lower than his own ever is, so the library's is kept above GTA's ground and he does not get up out of the street.
* **Look** (`kits/Blackout.json`): his parts are big and hold several things at once, so `split` in a kit takes a box, or the largest connected piece, out of a part before a panel is
  fitted. The cockpit's halves are on his chest, the engines, sponsons and tail on shoulders and arms, the rotor's cap on the hub, a blade on each of his six. `free` lets a
  panel have its own size in every direction, `least` says how small it may get, `with` cuts a piece out together with another.
* **39 of his parts are both robot and helicopter;** the other two characters share none. Those keep their own shape in the change, or scraps of the Iron Mule hang on the robot.
* **His blades.** The six on his back are the robot's own; the turning ones and the chassis are always hidden **[measured with `tf-fight`]**.
* **One rotor at a time.** The first version had GTA's rotor on whatever panel lay nearest; it was there before his own blades were gone, and tumbled **[seen in the game]**. The
  original spreads his blades, drops them, and a sixtieth of a second later shows a flat round part that turns in their place until he is the helicopter. `turns` in the kit puts GTA's
  rotor on that part, its axle on the part's: they differ by 1.0 degree and 7 cm **[measured]**.
  On the way back the original has no blades until 0.3 s after he stands; then they are there spread, and he folds them. `rotor.rs` fills that in: as soon as the part they are hinged to
  is there, his own blades take over from GTA's rotor and run down. `tf-rotor` counts the rotors in every frame.
  His blades are shorter than GTA's (7 m and 12 m) and one fewer, so where one takes over from the other the size jumps.

## The app on GTA's phone

GTA's phone is run by two scripts, `cellphone_controller` and `cellphone_flashhand`, and drawn by a Flash film for each of the three players. What follows was read from the user's own
copy of these, version 1.0.1158.16 **[measured]**; none of it is in this project but the numbers in `phone.rs`.

* The home screen has nine places. In Story Mode the ninth is empty but for one mission's tracker. A list says for each app its place, picture, page and the name of its script.
* The plugin puts an entry of its own into that list, marks the ninth place as taken and draws the icon, each time GTA has drawn its own. From then on GTA moves to it, opens it and
  goes back from it by itself.
* Opened, GTA asks for a script of the app's name and waits. There is none; the plugin takes the waiting back and draws the list with the phone's own calls.
* **These numbers move with every version of GTA.** Before anything is touched, the plugin looks for marks around them: the sizes of three lists, the names, scripts and hashes of two
  apps, the name of the phone's sounds, and states that make sense. All three lists have room for 37 **[measured in the game]**; the scripts only show how far they go through them,
  36 and 9, which the first version took for the sizes, and so it left the app away. A number fills only the lower half of its slot of eight bytes, and
  the upper half holds leftovers **[measured in the game]**: read whole, the page "1" was 2546915606529, and the second version stayed away too. If one is missing there is no app, and `log.txt` says so.
* While he is the robot, GTA's controls are off but for the pause menu and the phone. **[That GTA takes the phone out for the hidden player still has to be seen in the game.]**
* Others have done this before, for contacts and apps of their own: [iFruitAddon2](https://github.com/Bob74/iFruitAddon2) (MIT) and
  [iFruit Jailbreak](https://github.com/sruckstar/iFruitJailbreak). No code of theirs is used; that a missing script is harmless is known from the second.

### Beside it: a mod that brings every Online vehicle to story mode

**All MP Vehicles in SP** by andre500 (sruckstar), checked in December 2026 **[source]**:

* 4.0.1, 2 September 2026, 60 KB on [gta5-mods](https://www.gta5-mods.com/scripts/all-mp-vehicles-in-sp);
  [source on GitHub](https://github.com/sruckstar/gta5-all-mp-vehicles-in-sp), GPL-3.0. Its page says Enhanced is supported.
* Puts Online cars, aircraft and boats in traffic, car parks and Fort Zancudo. Includes the July 2026 update (since 4.0.0).
* Needs ScriptHookV and [ScriptHookVDotNet Enhanced](https://github.com/Chiheb-Bacha/ScriptHookVDotNetEnhanced),
  1.1.0.6, 2.7 MB, made for 1.0.1158.13. Nobody states that either works on 1.0.1158.16.
* It is separate from this mod, which does not need it, and no code is copied from it.
* `scripts/Vehicles-Mod.ps1` puts 4.0.0 and that loader in; `-Uninstall` leaves the folder as it was **[tested]**. The game ran with both on .16.

## The fight

* **His shots** are the original's: they fly, scatter, trail and go off as there. Gun 3.3 shots a second, about 40 m/s, falling in an arc; plasma 1 shot a
  second, eight pellets, about 200 m/s **[measured]**. Where one goes off (`tf_take_blasts`), GTA gets an unseen, silent bullet (gun) or explosion (plasma,
  one for pellets close together) in the player's name, so wounds, wrecks and the police follow GTA's rules. Its strength is **guessed**.
* **No arrests.** The hidden player stands still at the robot's feet, which the police take for giving up: two of three turns as the robot ended that way
  **[measured: a game's log]**. GTA is told every frame not to arrest him (`PREVENT_ARREST_STATE_THIS_FRAME`); an attempt that starts all the same is reset, and only
  one that holds on for 3 s, or a real "busted", ends the robot. In the game two attempts were shaken off and he stayed **[measured: a game's log]**.
* **How they look.** `effects.rs` takes the library's draws that are not parts of him and hands them to GTA as textured triangles (`DRAW_TEXTURED_POLY`),
  at most 900 of up to 3,400; the ones that fill most of the picture stay. GTA only mixes by alpha, so what the original adds as light has its brightness in
  the alpha of its own copy of the texture (`tfx_<character>.ytd`). Marks on the ground are left out. `tf-effects` draws what GTA is given as pictures.
  **[That GTA draws them all, and which side of a triangle it shows, still has to be judged in the game.]**
* **His lock** is the plugin's own (`tf_set_focus`): the original's knows nothing of GTA's walls and let go by itself. It takes who is under the crosshair, else
  who is close by or shoots at him, an empty car last, never through a wall, within 70 m; it aims ahead of who moves, keeps the camera on them, and holds until the key, their death or 80 m.
* **Sounds** are the library's, straight to the loudspeakers. `volume`, 0 while GTA is paused or he is being prepared; the original engine's hum is off
  while GTA drives. When he leaves, `log.txt` says what was played and that it reached the device.
* **His aim.** The original's crosshair lies above the middle of its own screen and starts past near things, so near people were missed
  **[measured with `tf-fight`]**. The library now takes the point the host aims at (`tf_set_aim`): the first thing in GTA under a crosshair in the middle.
  While he aims the camera goes past his shoulder, or he would stand in his own way.
* **His blows.** GTA's people and cars near him are the library's targets. His fists pass at 2.4 to 3.2 m, over people's heads, so for a second after the key
  whoever is within 13 m counts as 3.6 m tall, 1 m wide and solid; unsolid or 0.6 m wide he lunges past. And he is told whom the blow is for: the nearest in
  front of him, or where he steers. 18 of 18 places up to 12 m away, people and cars, are hit within 0.5 s **[measured]**.
* **Vanishing people.** At first people and cars disappeared when he touched them. The player was moved every
  frame with the last argument of `SET_ENTITY_COORDS_NO_OFFSET` set, which GTA takes as a leap that clears the place **[in the next game, without it, nobody vanished in the
  3.7 minutes and 18 collisions the log covers]**.
  Now it is not set, and the hidden car waits 25 m above. Should anyone still vanish within 8 m, `log.txt` says so, and after three the near ones are held.
* **Collision.** Cars are rows of solid circles for the library, so he stops 1.85 m from their side **[measured]**. In GTA a car that comes at him stops, one he
  walks into is pushed by its size, and people within 1.6 m of a moving robot are thrown aside. Above 6 to 8 m/s it hurts **[guessed]**. Works with `fight = no` too.
* **Picking up.** `grab.rs` offers the library the nearest one within 3.2 m in front of him; the library decides when he takes, throws or drops it, and says where
  his hands are. Vehicles and things are placed in the hands every frame, without collision. A person is pulled by the hips only, with one jolt a frame, so that arms, legs and
  head swing freely; how much a jolt does is measured all the time. In a simulation the hips stay within 0.3 to 0.9 m of a hand that tosses them 2 m up, from 30 to 120
  frames/s and whether a jolt counts 0.15 or 5 times as much as it says **[measured there]**; in the game a jolt counts 0.7 to 1.5, and they are at most 1.4 to 1.9 m off **[measured: a game's log]**. While he has it, GTA is told that it is needed, and gets it back afterwards. Thrown: a low arc to the crosshair at 27 (vehicle), 30 (person) or
  36 m/s (thing) **[guessed; the original's 30 to 75 are for its own world]**. A sudden loss of speed counts as the impact and does the harm **[guessed amounts]**.
* **Torn from the ground.** Most things of the street are fixed until something breaks them, and stayed in the air when he let go of them **[seen in the game: a bin and a sign, 3 of 3]**.
  While he lifts one it gets upward jolts of 3 to 20 m/s, one a frame, until GTA is seen to move it; what breaks off as a new object is what he holds then, and the stump
  stays. If nothing helps, a loose copy takes its place. And should GTA not move that either, the plugin flies it itself: a thrown arc, a bounce, and it lies there.
  `log.txt` says which it was, with the model's number.
* **Damage to him.** The hidden player stands at his feet, solid and unseen, with 20,000 health that is filled up every frame: what is missing was a hit.
  It becomes one of four of the original's hits (7.5, 20, 50, 125 of 1500 health). The limits between them are **guessed**; `log.txt` has the real numbers.
  Off his feet at most every 5 s. After a heavy hit the original spares him for about a second, so shells kill slower than bullets.
  In the car it is read from the car's body and engine, and from explosions beside it. His own explosions do not count.
* **The end.** At no health he falls, and 3 s later the player is back with his own health and armour. The player himself never dies of it.
* In the game, enemies do shoot at the unseen player; their bullets cost him 7.5 of his 1500 health each **[measured]**, so he is hard to beat.

## His radio voice, and the empty seat

* GTA has no script function that says what someone is about to say, and replacing the player's voice files would change him as a person too. So `voice.rs` cuts
  the player's own remarks off (`STOP_CURRENT_PLAYING_AMBIENT_SPEECH`, in the frame they begin) and finds the occasions itself: a loss of speed, GTA's
  counters for people and vehicles hit, stars, police cars near, air, roof, horn, radio. The limits and pauses are **guessed**.
* When GTA wanted him to speak and an occasion is known, he answers it even if it was too soon after the last. If none is known he keeps silent and the log says so.
* What the story says (conversations, telephone) is a different kind of speech, stays as it is, and is never talked over.
* `radio.rs` plays one line at a time on a sound channel of its own (Windows' waveOut); what matters more cuts in with a fade of 40 ms. Without a sound
  device the player keeps his voice.
* The driver: the hidden player was seen again once he sat in the car **[seen in the game]**. He is hidden after he gets in, by the visible flag and by an alpha
  of 0, and again whenever GTA shows him **[works in the game]**.

## Risks

| Risk | Answer |
|---|---|
| ScriptHookV's July build lists 1.0.1158.13, this game is .16 **[measured]** | one launch decides; its log says so |
| RageOpenV finds its patterns on .16? | its log says so in the same launch |
| The map export belongs to a game version | .13 and .16 have the same archives, collision files, maps and bounds **[measured]** |
| A few hundred objects | measured in the game; parts that always move together can be merged |
| Replacing collision while climbing or driving | tested outside the game first |
| Anything fails | one restore path: control, visibility, collision, camera, ground under the feet |

## Not there yet

More characters (each needs his kit, vehicle and measures), shooting as a car, marks on the ground.
