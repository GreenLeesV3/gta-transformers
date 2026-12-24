# Runs the finished plugin outside GTA: a stand-in ScriptHookV with a tiny world, the real library, the real map.
# close: switched off properly, twice. open: the game ends while he is still a Transformer.
# fight: he shoots, strikes someone down, is hit, and is destroyed.
# air: Starscream or Blackout flies, falls, flies again, and another one takes his place (Starscream if a car is asked for).
# phone: he is chosen in the app on GTA's phone, changed for another one, and sent away.
# ride: he changes back and forth, standing and at speed, and may not stand still for it; busy: the same with every core at work.
# Plays that do not measure time (close, open, fight, air, phone) can run side by side, each with its own -Folder.
param([ValidateSet('close', 'open', 'fight', 'air', 'phone', 'ride', 'busy')][string[]]$Plays = @('close', 'open', 'fight', 'air', 'phone', 'ride', 'busy'), [string]$Folder = 'stage', [string]$Character = 'BumbleBee')
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/Paths.ps1"
$stage = Join-Path $project "target/$Folder"
New-Item -ItemType Directory -Force "$stage/GtaTransformers" | Out-Null
$vs = & "${env:ProgramFiles(x86)}/Microsoft Visual Studio/Installer/vswhere.exe" -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
if (-not $vs) { throw 'The Visual C++ tools were not found.' }
$natives = Get-ChildItem (Join-Path $project 'target/release/build') -Recurse -Filter natives.rs | Where-Object FullName -match 'gta-transformers' | Sort-Object LastWriteTime | Select-Object -Last 1
[IO.File]::ReadAllLines($natives.FullName) | Where-Object { $_ -match '^pub const (\w+): u64 = (0x\w+);' } | ForEach-Object { "constexpr unsigned long long $($Matches[1]) = $($Matches[2]);" } | Set-Content "$stage/hashes.h"
$source = Join-Path $project 'tools/stage/stage.cpp'
$cl = "cl /nologo /std:c++17 /EHsc /O2 /I. `"$source`""
Push-Location $stage
try {
    cmd /c "`"$vs\VC\Auxiliary\Build\vcvars64.bat`" >nul 2>nul && $cl /DSTAGE_DLL /LD /Fe:ScriptHookV.dll && $cl /Fe:stage.exe" | Where-Object { $_ -match 'error' }
    if ($LASTEXITCODE) { throw 'The stage does not build.' }
    Copy-Item (Join-Path $project 'target/release/gta_transformers.dll') gta-transformers.asi -Force
    Copy-Item (Join-Path $project 'target/pack/parts.json'), (Join-Path $project 'target/lib/tf_characters.dll') GtaTransformers -Force
    $config = [IO.File]::ReadAllText((Join-Path $project 'config/config.ini')) -replace '(?m)^map =.*$', "map = $($Paths.map -replace '\\', '/')"
    # Everything of the sound is worked out, but nobody is to hear it.
    $config = $config -replace '(?m)^volume =.*$', 'volume = 0.001'
    $config = $config -replace '(?m)^voice_volume =.*$', 'voice_volume = 0.001'
    [IO.File]::WriteAllText("$stage/GtaTransformers/config.ini", $config)
    if (Test-Path -LiteralPath $Paths.voice) { & "$PSScriptRoot/Voice-Pack.ps1" -From $Paths.voice -To "$stage/GtaTransformers" }
    $failed = 0
    foreach ($play in $Plays) {
        $who = if ($play -eq 'air' -and $Character -eq 'BumbleBee') { 'Starscream' } else { $Character }
        "== $play"
        [IO.File]::WriteAllText("$stage/GtaTransformers/config.ini", ($config -replace '(?m)^character =.*$', "character = $who"))
        if ($play -eq 'busy') { & ./stage.exe gta-transformers.asi ride 14 $who } else { & ./stage.exe gta-transformers.asi $play $who }
        "exit code $LASTEXITCODE"
        $failed += [int]($LASTEXITCODE -ne 0)
        Get-Content GtaTransformers/log.txt | Where-Object { $_ -notmatch 'not in the pack' }
    }
    if ($failed) { throw "$failed of $($Plays.Count) plays failed." }
} finally { Pop-Location }
'All plays passed.'
