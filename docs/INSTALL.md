# Installing

The mod is built on your PC from your own copies of both games. Nothing from them is downloaded, and nothing made from them may be shared.

## 1. What you need

| | |
|---|---|
| Windows | 10 or 11, 64-bit |
| **GTA V Enhanced** | tested with 1.0.1158.16 from Steam. The older "Legacy" version does not work |
| **Transformers: The Game** | the PC version of 2007, installed. Not the console versions, not the later film games |
| Memory | 3 GB free while building |
| Disk | about 12 GB, of which 2 GB stay in use for the map |

## 2. Tools

```powershell
winget install Microsoft.PowerShell
```

```powershell
winget install Git.Git
```

```powershell
winget install Rustlang.Rustup
```

```powershell
winget install Microsoft.DotNet.SDK.8
```

```powershell
winget install Kitware.CMake
```

You also need Microsoft's C++ compiler: install the [Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) and tick
**Desktop development with C++**.

Then open a **new** PowerShell 7 window (`pwsh`). If Windows refuses to run scripts, this allows them in the current window:

```powershell
Set-ExecutionPolicy -Scope Process Bypass
```

## 3. The code

Put it somewhere it can stay: the map made in step 6 is read while you play.

```powershell
git clone https://github.com/GreenLeesV3/gta-transformers
```

```powershell
cd gta-transformers
```

```powershell
scripts/Get-Tools.ps1
```

`Get-Tools.ps1` fetches four source projects into `vendor/`, at fixed revisions, builds the pack loader RageOpenV, and downloads the Rust libraries.

## 4. ScriptHookV

Its author does not allow passing it on, so you download it yourself, from <http://www.dev-c.com/gtav/scripthookv/>. Take **both** downloads on that page
and unpack them like this:

```
gta-transformers/
  vendor/
    ScriptHookV/bin/ScriptHookV.dll        the main download
    ScriptHookV_SDK/inc/main.h             the SDK
```

It must be a version that knows GTA V Enhanced. If it does not list your game version, the installer warns you, and only starting the game shows whether it
works: the build of July 2026 lists 1.0.1158.13 and works with 1.0.1158.16 too.

## 5. Where your games are

Nothing to do if both are in their usual folders. Otherwise:

* **GTA**: make a file `local.json` in the project's folder.

  ```json
  { "gta": "D:/SteamLibrary/steamapps/common/Grand Theft Auto V Enhanced" }
  ```

  The same file can name the other places in [scripts/Paths.ps1](../scripts/Paths.ps1).
* **Transformers**: set `TF_GAME_DIR` for good, then sign out of Windows and in again, so that GTA sees it too.

  ```powershell
  [Environment]::SetEnvironmentVariable('TF_GAME_DIR', 'D:\Games\Transformers - The Game', 'User')
  ```

Now see what is missing. The map is still allowed to be:

```powershell
scripts/Check-Setup.ps1
```

## 6. GTA's map

The library needs the shape of the world. This reads it from your game into `data/world-map`, about 2 GB, in a few minutes. The game
is only read.

```powershell
scripts/Export-World.ps1
```

**Keep that folder**, and the project's folder with it.

## 7. Build

```powershell
scripts/Build.ps1
```

The first time this compiles the character library with a whole game engine, which takes long: about half an hour on the author's PC. Later builds take
a few minutes. Nothing is written outside the project's folder.

## 8. Install

Close GTA first.

```powershell
scripts/Install.ps1
```

It only adds files; none of the game's own is changed:

| In GTA's folder | |
|---|---|
| `gta-transformers.asi`, `GtaTransformers/` | the mod, its settings and logs |
| `mods/update/x64/dlcpacks/tfparts/` | the characters' parts |
| `newmods/common/data/dlclist.xml` | the game's list of packs with one more line |
| `ScriptHookV.dll`, `dinput8.dll`, `xinput1_4.dll`, `args.txt`, `RageOpenV.asi`, `RageOpenV.ini` | the loaders. Those you have already are kept |

`args.txt` starts GTA without BattlEye. If BattlEye still comes up, turn it off for GTA V in the Rockstar Games Launcher's settings.
**With these files in place, do not go online.** Remove the mod first.

Start **Story Mode**, stand outdoors and press **F9**. What you can do then is in [PLAYING](PLAYING.md).

## Updating

* **The mod:** `git pull`, then `scripts/Get-Tools.ps1`, `scripts/Build.ps1 -Library` and `scripts/Install.ps1`. Your settings stay.
* **After a GTA update:** `scripts/Build.ps1` and `scripts/Install.ps1`, because the list of packs belongs to the game's version. ScriptHookV usually needs an
  update too; until it has one, scripts do not run.

## Removing

```powershell
scripts/Install.ps1 -Uninstall
```

This takes out exactly what was added. A file that another mod changed since is left, and the script says so.

## When something goes wrong

Look at `GtaTransformers/log.txt`, `GtaTransformers/fault.log`, `ScriptHookV.log` and `RageOpenV.log` in GTA's folder.

| What you see | Try |
|---|---|
| `Check-Setup.ps1` says FAIL | the line below it says what to do |
| The library build runs out of memory | close other programs, then start it again; it carries on |
| `The parts pack was built for GTA '...'` | GTA was updated: `scripts/Build.ps1`, then `scripts/Install.ps1` |
| `OpenIV.asi does the same as RageOpenV` | only one of them can run; take the other out |
| GTA does not start | `scripts/Install.ps1 -Uninstall`. If it starts then, the loaders do not know your game version yet |
| F9 does nothing | is there a `ScriptHookV.log`, and does it name `gta-transformers.asi`? If not, ScriptHookV did not load |
| "The Transformer's parts are not installed" | `RageOpenV.log` says whether the pack was found or the loader turned itself off for your game version |
| "the map folder in config.ini is not complete" | the project's folder was moved: correct `map` in `config.ini` |
| Transformers is not found, only inside GTA | set `TF_GAME_DIR` as in step 5, then sign out and in |
| He does not appear | stand outdoors, with 6 m of room above and around you |

Still stuck? [Open an issue](https://github.com/GreenLeesV3/gta-transformers/issues) with what `Check-Setup.ps1` prints and the text of `log.txt`. Never attach
files from either game.
