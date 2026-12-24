# Puts the mod into GTA V Enhanced, and with -Uninstall takes it out again, leaving the folder as it was.
# Only adds files beside the game: no file of the game itself is changed.
param(
    # Left out: from Paths.ps1.
    [string]$GtaRoot, [string]$Map, [string]$ScriptHook, [string]$RageOpenV, [string]$Voice,
    [switch]$Uninstall
)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/Paths.ps1"
if (-not $GtaRoot) { $GtaRoot = $Paths.gta }
if (-not $Map) { $Map = $Paths.map }
if (-not $ScriptHook) { $ScriptHook = $Paths.scriptHook }
if (-not $RageOpenV) { $RageOpenV = $Paths.rageOpenV }
if (-not $Voice) { $Voice = $Paths.voice }
$exe = Join-Path $GtaRoot 'GTA5_Enhanced.exe'
if (-not (Test-Path -LiteralPath $exe)) { throw "$GtaRoot is not GTA V Enhanced." }
if (Get-Process -Name GTA5_Enhanced, GTA5_Enhanced_BE -ErrorAction SilentlyContinue) { throw 'Close GTA V first.' }
$manifest = Join-Path $GtaRoot 'GtaTransformers/installed.json'
$list = 'newmods/common/data/dlclist.xml'
$entry = '<Item>dlcpacks:/tfparts/</Item>'
function Hash([string]$path) { (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash }
function Save-Manifest($files) {
    New-Item -ItemType Directory -Force (Split-Path $manifest) | Out-Null
    [ordered]@{ Game = (Get-Item -LiteralPath $exe).VersionInfo.FileVersion; Installed = (Get-Date -Format o); Files = @($files.GetEnumerator() | ForEach-Object { [ordered]@{ Name = $_.Key; Sha256 = $_.Value } }) } | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath $manifest
}
# What an earlier install put there: name -> hash.
$ours = [ordered]@{}
if (Test-Path -LiteralPath $manifest) { (Get-Content -LiteralPath $manifest -Raw | ConvertFrom-Json).Files | ForEach-Object { $ours[$_.Name] = $_.Sha256 } }

if ($Uninstall) {
    if (-not $ours.Count) { 'Nothing to remove: the mod is not installed.'; return }
    foreach ($name in $ours.Keys) {
        $path = Join-Path $GtaRoot $name
        if (-not (Test-Path -LiteralPath $path)) { continue }
        if ((Hash $path) -eq $ours[$name] -or $name -like 'GtaTransformers/*') { Remove-Item -LiteralPath $path -Force; continue }
        if ($name -eq $list) {
            # Another mod has added itself: only our line goes.
            $kept = [IO.File]::ReadAllText($path) -replace ('[ \t]*' + [regex]::Escape($entry) + '\r?\n?'), ''
            [IO.File]::WriteAllText($path, $kept)
        } else { "Left in place, because it was changed since: $name" }
    }
    # Our own folder holds only what we put or wrote there.
    foreach ($name in 'log.txt', 'fault.log', 'installed.json') { Remove-Item -LiteralPath (Join-Path $GtaRoot "GtaTransformers/$name") -Force -ErrorAction Ignore }
    foreach ($name in 'cache', 'voice') {
        $path = Join-Path $GtaRoot "GtaTransformers/$name"
        if (Test-Path -LiteralPath $path) { Remove-Item -LiteralPath $path -Recurse -Force }
    }
    foreach ($log in 'RageOpenV.log', 'ScriptHookV.log', 'asiloader.log') {
        $loader = @{ 'RageOpenV.log' = 'RageOpenV.asi'; 'ScriptHookV.log' = 'ScriptHookV.dll'; 'asiloader.log' = 'dinput8.dll' }[$log]
        if ($ours.Contains($loader)) { Remove-Item -LiteralPath (Join-Path $GtaRoot $log) -Force -ErrorAction Ignore }
    }
    foreach ($dir in 'GtaTransformers', 'mods/update/x64/dlcpacks/tfparts', 'mods/update/x64/dlcpacks', 'mods/update/x64', 'mods/update', 'mods', 'newmods/common/data', 'newmods/common', 'newmods') {
        $path = Join-Path $GtaRoot $dir
        if ((Test-Path -LiteralPath $path) -and -not (Get-ChildItem -LiteralPath $path -Force)) { Remove-Item -LiteralPath $path -Force }
    }
    'Removed. GTA V is as it was before.'
    return
}

$version = (Get-Item -LiteralPath $exe).VersionInfo.FileVersion
$built = Get-Content (Join-Path $project 'target/pack/game-version.txt') -ErrorAction Ignore
if ($built -ne $version) { throw "The parts pack was built for GTA '$built', this is $version. Run scripts/Build.ps1 again." }
foreach ($f in 'scene.json', 'instances.jsonl', 'materials.json') { if (-not (Test-Path -LiteralPath (Join-Path $Map $f))) { throw "The map folder $Map has no $f." } }
foreach ($other in 'OpenIV.asi', 'OpenRPF.asi') { if (Test-Path -LiteralPath (Join-Path $GtaRoot $other)) { throw "$other does the same as RageOpenV; remove one of them first." } }
$known = [Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes((Join-Path $ScriptHook 'ScriptHookV.dll')))
if (-not $known.Contains($version)) { Write-Warning "This ScriptHookV does not name GTA $version. The first start shows whether it works." }

$work = Join-Path $project 'target/install'
New-Item -ItemType Directory -Force $work | Out-Null
$config = [IO.File]::ReadAllText((Join-Path $project 'config/config.ini')) -replace '(?m)^map =[^\r\n]*', "map = $($Map -replace '\\', '/')"
[IO.File]::WriteAllText("$work/config.ini", $config)
[IO.File]::WriteAllText("$work/RageOpenV.ini", "[config]`r`nconsole=false`r`n[log]`r`ninfo=true`r`nmods=true`r`nrpf=false`r`ndevice=true`r`n")
$listed = Join-Path $project "target/pack/$list"
$there = Join-Path $GtaRoot $list
if ((Test-Path -LiteralPath $there) -and -not ($ours.Contains($list) -and $ours[$list] -eq (Hash $there))) {
    # Another mod's list: keep it, add our line.
    $text = [IO.File]::ReadAllText($there)
    if (-not $text.Contains($entry)) { $text = $text.Insert($text.LastIndexOf('</Paths>'), "`t$entry`r`n`t") }
    $listed = "$work/dlclist.xml"
    [IO.File]::WriteAllText($listed, $text)
}
# Loaders that are there already stay; ours are always the newest.
$loaders = [ordered]@{
    'ScriptHookV.dll' = "$ScriptHook/ScriptHookV.dll"; 'dinput8.dll' = "$ScriptHook/dinput8.dll"; 'xinput1_4.dll' = "$ScriptHook/xinput1_4.dll"; 'args.txt' = "$ScriptHook/args.txt"
    'RageOpenV.asi' = $RageOpenV; 'RageOpenV.ini' = "$work/RageOpenV.ini"
}
$own = [ordered]@{
    'GtaTransformers/tf_characters.dll' = "$project/target/lib/tf_characters.dll"
    'GtaTransformers/parts.json' = "$project/target/pack/parts.json"
    'GtaTransformers/config.ini' = "$work/config.ini"
    'mods/update/x64/dlcpacks/tfparts/dlc.rpf' = "$project/target/pack/mods/update/x64/dlcpacks/tfparts/dlc.rpf"
    $list = $listed
    'gta-transformers.asi' = "$project/target/release/gta_transformers.dll"
}
foreach ($source in @($loaders.Values) + @($own.Values)) { if (-not (Test-Path -LiteralPath $source)) { throw "Missing: $source" } }
foreach ($set in $loaders, $own) {
    foreach ($name in @($set.Keys)) {
        $to = Join-Path $GtaRoot $name
        $exists = Test-Path -LiteralPath $to
        if ($exists -and $set -eq $loaders -and -not $ours.Contains($name)) { "Kept: $name"; continue }
        # Your settings survive an update.
        if ($exists -and $name -eq 'GtaTransformers/config.ini') {
            # Settings that are new in this version are added at the end.
            $have = [IO.File]::ReadAllText($to)
            # Before there was a `volume`, his sounds were off for everyone, and GTA's weapons stood in for his. Nobody chose that.
            if ($have -notmatch '(?m)^\s*volume\s*=') {
                $have = $have -replace '(?m)^sound = no', 'sound = yes' -replace '(?m)^(; GTA''s weapons for his gun|; Others to try: WEAPON_|shot =|blast =)[^\n]*\n', ''
                [IO.File]::WriteAllText($to, $have)
            }
            $new = [regex]::Matches($config, '(?m)^(\w+) =[^\r\n]*') | Where-Object { $have -notmatch "(?m)^\s*$($_.Groups[1].Value)\s*=" } | ForEach-Object Value
            if ($new) { [IO.File]::WriteAllText($to, $have.TrimEnd() + "`r`n`r`n; New in this version`r`n" + ($new -join "`r`n") + "`r`n") }
            continue
        }
        New-Item -ItemType Directory -Force (Split-Path $to) | Out-Null
        # Written down first, so that a half-finished install can be removed too.
        $ours[$name] = Hash $set[$name]
        Save-Manifest $ours
        Copy-Item -LiteralPath $set[$name] -Destination $to -Force
    }
}
if (Test-Path -LiteralPath $Voice) { & "$PSScriptRoot/Voice-Pack.ps1" -From $Voice -To (Join-Path $GtaRoot 'GtaTransformers') }
"Installed for GTA V Enhanced $version."
'Start Story Mode with BattlEye off, stand outdoors and press F9; F10 brings the next character. To remove everything: scripts/Install.ps1 -Uninstall'
