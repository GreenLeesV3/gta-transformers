# Installs into and removes from a pretend game folder, and checks that nothing is left or lost.
param([string]$Game)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/Paths.ps1"
if (-not $Game) { $Game = $Paths.gta }
$root = Join-Path $project 'target/pretend-game'
$install = Join-Path $PSScriptRoot 'Install.ps1'
function Look { (Get-ChildItem $root -Recurse -File | Sort-Object FullName | ForEach-Object { "$($_.FullName.Substring($root.Length)) $((Get-FileHash $_.FullName).Hash)" }) -join "`n" }
function Fresh {
    if (Test-Path $root) { Remove-Item $root -Recurse -Force }
    New-Item -ItemType Directory $root | Out-Null
    # A hard link would do for the version, but a copy can never touch the real one.
    Copy-Item "$Game/GTA5_Enhanced.exe" $root
}
$pack = Join-Path $project 'target/pretend-voice'
$bad = 0
function Check($what, $good) { if (-not $good) { $script:bad++ }; "$(if ($good) { 'ok  ' } else { 'FAIL' }) $what" }
try {
    Fresh
    # A voice pack: one line, and two things that have no business in it.
    New-Item -ItemType Directory -Force $pack, "$pack/audio" | Out-Null
    Set-Content "$pack/manifest.json" '[]'; Set-Content "$pack/audio/a b_01.wav" 'x'; Set-Content "$pack/audio/run.exe" 'x'
    Compress-Archive "$pack/*" "$pack.zip" -Force
    $before = Look
    & $install -GtaRoot $root -Voice "$pack.zip" | Out-Null
    $voice = @(Get-ChildItem "$root/GtaTransformers/voice" -Recurse -File)
    Check 'everything is there' ((Get-ChildItem $root -Recurse -File).Count - $voice.Count -eq 14)
    Check 'the voice pack is there, and nothing else of it' (($voice.Name | Sort-Object) -join ',' -eq 'a b_01.wav,manifest.json,source.txt')
    Set-Content "$pack/manifest.json" '[ ]'
    & $install -GtaRoot $root -Voice $pack | Out-Null
    Check 'another pack, from a folder, takes its place' ((Get-Content "$root/GtaTransformers/voice/BumbleBee/manifest.json") -eq '[ ]')
    Check 'the map is filled in' ((Get-Content "$root/GtaTransformers/config.ini" -Raw) -match '(?m)^map = \w:/')
    Set-Content "$root/GtaTransformers/log.txt" 'x'; Set-Content "$root/ScriptHookV.log" 'x'
    New-Item -ItemType Directory "$root/GtaTransformers/cache" | Out-Null; Set-Content "$root/GtaTransformers/cache/a" 'x'
    # Mine, from before there was a `jump`.
    $old = (Get-Content "$root/GtaTransformers/config.ini" -Raw) -replace '(?m)^jump =.*$', '; mine' -replace '(?m)^volume =.*$', 'shot = WEAPON_RAYCARBINE' -replace '(?m)^sound = yes', 'sound = no'
    Set-Content "$root/GtaTransformers/config.ini" $old
    & $install -GtaRoot $root | Out-Null
    Check 'an update keeps the settings' ((Get-Content "$root/GtaTransformers/config.ini" -Raw) -match '(?s); mine.*jump = 1.25')
    $now = Get-Content "$root/GtaTransformers/config.ini" -Raw
    Check 'an update from before his own sounds and weapons turns them on' ($now -match '(?m)^sound = yes' -and $now -match '(?m)^volume = 0.5' -and $now -notmatch 'shot =')
    Set-Content "$root/GtaTransformers/config.ini" ($now -replace '(?m)^sound = yes', 'sound = no')
    & $install -GtaRoot $root | Out-Null
    Check 'who turns them off afterwards keeps it' ((Get-Content "$root/GtaTransformers/config.ini" -Raw) -match '(?m)^sound = no')
    & $install -GtaRoot $root -Uninstall | Out-Null
    Check 'removed without a trace' ((Look) -eq $before -and (Get-ChildItem $root).Count -eq 1)
    # A folder with another mod in it.
    New-Item -ItemType Directory "$root/newmods/common/data" -Force | Out-Null
    [IO.File]::WriteAllText("$root/newmods/common/data/dlclist.xml", "<Paths>`r`n`t<Item>dlcpacks:/other/</Item>`r`n</Paths>")
    Set-Content "$root/ScriptHookV.dll" 'theirs'; Set-Content "$root/ScriptHookV.log" 'theirs'
    $before = (Look) -replace 'dlclist.xml \w+', ''
    & $install -GtaRoot $root | Out-Null
    $list = Get-Content "$root/newmods/common/data/dlclist.xml" -Raw
    Check 'both packs are listed' ($list.Contains('/other/') -and $list.Contains('/tfparts/'))
    # And yet another one comes later.
    [IO.File]::WriteAllText("$root/newmods/common/data/dlclist.xml", $list.Replace('</Paths>', "`t<Item>dlcpacks:/third/</Item>`r`n</Paths>"))
    & $install -GtaRoot $root -Uninstall | Out-Null
    $list = Get-Content "$root/newmods/common/data/dlclist.xml" -Raw
    Check 'their files and lines stay' (((Look) -replace 'dlclist.xml \w+', '') -eq $before -and $list.Contains('/other/') -and $list.Contains('/third/') -and -not $list.Contains('/tfparts/'))
} finally { foreach ($p in $root, $pack, "$pack.zip") { if (Test-Path $p) { Remove-Item $p -Recurse -Force } } }
if ($bad) { throw "$bad checks failed." }
