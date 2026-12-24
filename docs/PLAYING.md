# Playing

Start Story Mode with BattlEye off. Stand outdoors, on foot, and press **F9**. F9 turns you back at any time. The first time after starting GTA takes a
few seconds, because his files are read.

**F10** brings the next character: BumbleBee, Starscream or Blackout. While you are one, the next takes his place; otherwise F9 will bring him.

## On the phone

Take out GTA's phone (arrow up; up on the pad's cross). *Transformers*, two arrows, is the last icon. Choose one of them, or *Back to normal*; the tick is who
you are now. It works as yourself, as the robot and as the vehicle. While the phone is up its buttons are the phone's: the robot can only walk.

The app knows the phone of GTA V Enhanced 1.0.1158.16. In another version it stays away, `log.txt` says so, and the keys do the same. It is also away during
the one mission that needs its place for a tracker. `phone = no` takes it off.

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

## Blackout

* T makes him GTA's Iron Mule, hanging in the air with its blades at full speed. Like the jet it needs about 22 m of free sky.
* He flies as GTA's helicopters do, and can hover and land. The wheels come out by themselves near the ground and go in higher up. T works in the air and
  after landing.
* His gun throws spinning stars, his other weapon heavy discs that explode. He is nearly 10 m tall: his blows reach far, and a post he swings goes over
  people closer than about 11 m.
* The Iron Mule has no guns of its own. He has no voice pack.

## Fighting

* A blow goes for the nearest one in front of him, or where you steer. With a lock it goes for the one he is locked on.
* The lock takes whoever is under the crosshair, else someone close by or shooting at you. Four yellow corners mark them. It lets go when they are
  dead, gone or about 80 m away.
* The gun's shots are slow and drop a little, as in his own game. The plasma is a spread of eight: best up close.
* The bar shows his health. Left alone for 8 seconds he repairs himself. When he is destroyed you are yourself again, unhurt; F9 brings him back.
* He stops at cars or pushes them, and knocks people aside. Starscream and Blackout run over the roof of a car they meet lengthways. The police notice; they shoot, but cannot arrest him.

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
| `character` | `BumbleBee` | who F9 brings first: `BumbleBee`, `Starscream` or `Blackout` |
| `key` | `F9` | F1 to F12, a letter or a digit |
| `next` | `F10` | the next character |
| `phone` | `yes` | the app on GTA's phone |
| `car` | `phoenix` | GTA's model name of his vehicle form; `none`: the original's own car and driving |
| `paint`, `stripes` | `255 170 8`, `12 12 12` | red green blue |
| `starscream_car`, `_paint`, `_stripes` | `raiju`, `66 80 92`, `30 34 40` | the same for Starscream; `none` (the original's own flying) is untested |
| `blackout_car`, `_paint`, `_stripes` | `cargobob5`, `68 80 88`, `40 48 54` | the same for Blackout |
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

Which piece goes where is set in `tools/part-pack/kits/`, one file for each character, fitted to the phoenix, the raiju and the cargobob5 (Iron Mule). Others work, but may sit less well.

### More cars in traffic

`scripts/Vehicles-Mod.ps1` can put in *All MP Vehicles in SP*, a separate mod you download yourself (see THIRD-PARTY-NOTICES). It is not needed.

```powershell
scripts/Vehicles-Mod.ps1 -Mod <unpacked mod> -Loader <unpacked ScriptHookVDotNet Enhanced>
```
