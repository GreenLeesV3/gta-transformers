# His radio voice

He speaks through his radio: the player's own remarks are silenced while you are a Transformer, and a line from the pack is played
on the same occasions. Switched back, you hear the player's own voice again. Without a pack nothing changes.

BumbleBee's pack is in `voice/BumbleBee`: 264 short lines, cut together from songs with radio tuning between them. They contain explicit language. The songs belong
to their owners, and the lines are not under this project's licence: see [THIRD-PARTY-NOTICES](../THIRD-PARTY-NOTICES.md).

## Using another

`scripts/Install.ps1` puts BumbleBee's in by itself. For one of your own:

1. Name it in `local.json` in the project's folder: `"voice": "D:/somewhere/my-pack.zip"` (a zip or a folder).
2. Run `scripts/Install.ps1`. It is copied to `GtaTransformers/voice/BumbleBee` beside the game; removing the mod removes it.
3. In `GtaTransformers/config.ini`: `voice = no` turns it off, `voice_volume` (0 to 1) says how loud it is.

## Making one

`manifest.json` is a list with one entry for each line; the rest of an entry is ignored:

```json
[{ "event": "crash_car", "mood": "normal", "path": "audio/crash_car_01.wav", "duration_ms": 918 }]
```

The files are WAV: one channel, 48,000 Hz, 16 bits. `mood` is `normal` or `angry`; angry ones are used from three stars on, or after three crashes within
20 seconds. Other moods are ignored, and so are events that are not in this table: 168 of BumbleBee's lines are used so far.

| `event` | When |
|---|---|
| `crash_car`, `crash_generic` | a hard crash or one into something fixed; a lighter one with another vehicle |
| `crash_generic_interrupt` | a hard crash while he is saying something |
| `car_hit_ped` | someone is run over |
| `vehicle_collide_bird_generic`, `_dog`, `_deer`, `_horse`, `_onroad_animal_generic`, `_offroad_animal_generic` | an animal is |
| `near_miss_vehicle` | past another vehicle at speed with less than about a metre between |
| `vehicle_jump`, `vehicle_flipped`, `vehicle_on_fire` | in the air for 0.8 s; on his roof; burning |
| `get_wanted_level`, `police_pursuit_false_alarm` | the first star; the last one is gone |
| `chased_by_police`, `cant_lose_enemy` | now and then while the police are close; the second after 45 s |
| `spot_police` | a police car comes near and nobody is after him |
| `start_car_panic` | he becomes the car with the police after him |
| `arrested` | the police try to arrest him |
| `generic_out_of_my_way`, `hurry_up` | the horn, with a person or a waiting car in front |
| `turn_radio_on`, `turn_radio_off`, `radio_like`, `radio_dislike`, `listen_to_radio` | what you do with the car's radio |

The police's occasions count for the robot too, all others only for the car. Nothing is said during the story's conversations and telephone calls.
`log.txt` names every line he says, and every time GTA wanted the player to speak and no occasion was known.
