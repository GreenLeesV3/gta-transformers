# Playing

Start Story Mode with BattlEye off. Stand outdoors, on foot, and press **F9**. F9 turns you back at any time. The first time after starting GTA takes a
few seconds, because his files are read.

**F10** brings the next character, BumbleBee or Starscream. While you are one, the other takes his place; otherwise F9 will bring him.

## Controls

| Robot | Keyboard | Pad |
|---|---|---|
| Move | WASD | left stick |
| Camera | mouse | right stick |
| Jump | Space | A |
| Hit | E | X |
| Transform | T | Y |
| Block | Shift | LT |
| Grab, throw | Q | B |
| Gun | left mouse | RT |
| Plasma | right mouse | RB |
| Lock on, press again to let go | middle mouse or F | LB |

As a car he has GTA's driving, camera and keys. T or Y changes back, also in the air.

## Starscream

* T makes him the jet, already flying. It needs about 22 m of free sky above him.
* As the jet he has GTA's flying, guns and missiles. The wheels start folded in; GTA's key for them (G) and its hover mode work as in any Raiju.
* T in the air makes him the robot, who falls and lands unhurt; T on the way down makes him the jet again.
* A jet that is destroyed ends him, and you stand on the ground below as yourself.
* His gun is quick and his other weapon fires rockets. He is about 9 m tall, so his blows reach far. A post he swings goes over people close to him.
* He has no voice pack: remarks are the player's own.

## Fighting

* A blow goes for the nearest one in front of him, or where you steer. With a lock it goes for the one he is locked on.
* The lock takes whoever is under the crosshair, else someone close by or shooting at you. Four yellow corners mark them. It lets go when they are
  dead, gone or about 80 m away.
* The gun's shots are slow and drop a little, as in his own game. The plasma is a spread of eight: best up close.
* The bar shows his health. Left alone for 8 seconds he repairs himself. When he is destroyed you are yourself again, unhurt; F9 brings him back.
* He stops at cars or pushes them, and knocks people aside. The police notice; they shoot, but cannot arrest him.

## Picking up and throwing

* Q takes the nearest one in front of him: people, dead or alive, cars and vans, motorcycles, and loose things of the street. Not buses and trucks.
* What is fixed to the ground breaks loose when he lifts it. A person hangs limp from his hand.
* Q or E throws it where the crosshair is, or at the one he is locked on. T puts it down.
* A post or another long thin thing stays in his hand: E swings it, Q throws it.
* With his hands full he does not jump, shoot or transform. A heavy hit makes him drop it.
* What he throws hurts whom it hits, and a car thrown hard enough burns. The police notice. With `fight = no` he picks up nothing.

## Climbing

Jump at a wall that is flat across his whole width, about 4 m, and keep pushing forward. Narrow or stepped walls do not work.

## Settings

`GtaTransformers/config.ini` in GTA's folder. Changes count from the next start of the game, and an update keeps them.

| Setting | Usual | |
|---|---|---|
| `character` | `BumbleBee` | who F9 brings first: `BumbleBee` or `Starscream` |
| `key` | `F9` | F1 to F12, a letter or a digit |
| `next` | `F10` | the next character |
| `car` | `phoenix` | GTA's model name of his vehicle form; `none`: the original's own car and driving |
| `paint`, `stripes` | `255 170 8`, `12 12 12` | red green blue |
| `starscream_car`, `_paint`, `_stripes` | `raiju`, `66 80 92`, `30 34 40` | the same for Starscream; `none` (the original's own flying) is untested |
| `fight` | `yes` | `no`: he hurts nobody and nobody notices him |
| `map` | filled in | the folder with GTA's collision |
| `sound`, `volume` | `yes`, `0.5` | his own sounds, 0 to 1 |
| `voice`, `voice_volume` | `yes`, `0.7` | he speaks [through his radio](VOICE.md) |
| `mouse`, `stick`, `invert` | `1.0`, `1.0`, `no` | camera |
| `jump` | `1.25` | how quick a jump is: 1.0 as in the original, more is heavier (0.5 to 2.0) |
| `timing` | `yes` | writes how long things take to `log.txt` |

### Another car or colour

The robot wears pieces of the car, so they have to be made again. Change `car`, `paint` or `stripes`, close GTA, then:

```powershell
scripts/Build.ps1
```

```powershell
scripts/Install.ps1
```

Which piece goes where is set in `tools/part-pack/kits/BumbleBee.json` and `Starscream.json`, fitted to the phoenix and the raiju. Others work, but may sit less well.

### More cars in traffic

`scripts/Vehicles-Mod.ps1` can put in *All MP Vehicles in SP*, a separate mod you download yourself (see THIRD-PARTY-NOTICES). It is not needed.

```powershell
scripts/Vehicles-Mod.ps1 -Mod <unpacked mod> -Loader <unpacked ScriptHookVDotNet Enhanced>
```
