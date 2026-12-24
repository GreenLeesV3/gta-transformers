# Builds everything the installer needs, from your own copies of both games. Nothing is written outside this project.
param(
    [string]$GtaRoot,
    [string[]]$Characters = @('BumbleBee', 'Starscream', 'Blackout'),
    # The source of the character library: read, never changed.
    [string]$Port,
    # The optimised character library. It takes about half an hour, so it is only built when asked for or missing.
    [switch]$Library
)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/Paths.ps1"
if (-not $GtaRoot) { $GtaRoot = $Paths.gta }
if (-not $Port) { $Port = $Paths.port }
$env:GTA_NATIVES = $Paths.natives; $env:SHV_SDK = $Paths.sdk
Set-Location $project
function Run([string]$what, [scriptblock]$do) { & $do; if ($LASTEXITCODE) { throw "$what failed." } }
$lib = 'target/lib/tf_characters.dll'
if ($Library -or -not (Test-Path $lib)) {
    # See docs/LIBRARY-ISSUES.md 1 for why Build-Plugin.ps1 -Release is not called.
    $free = (Get-CimInstance Win32_OperatingSystem).FreePhysicalMemory / 1MB
    if ($free -lt 3) { throw "Only $([math]::Round($free, 1)) GB of memory is free; the library needs 3." }
    # Built from a private copy with our patches in it; the port's own folder is only read.
    robocopy $Port target/port /MIR /XD target dist .git docs /XF .git .fetched /NFL /NDL /NJH /NJS /NP | Out-Null
    if ($LASTEXITCODE -ge 8) { throw 'The port could not be copied.' }
    Run 'The patches' {
        git -C target/port init -q
        # Newer versions of the port have the first one in them already, and may have the second.
        $in = { param($file, $text) Select-String -LiteralPath "target/port/crates/$file" -SimpleMatch $text -Quiet }
        if (-not (& $in 'tf-capi/include/tf_characters.h' 'tf_carry_vehicle')) { git -C target/port apply --whitespace=nowarn --ignore-whitespace "$project/patches/port.patch"; if ($LASTEXITCODE) { return } }
        if (-not (& $in 'tf-bevy/src/actor.rs' 'host_flies')) { git -C target/port apply --whitespace=nowarn --ignore-whitespace "$project/patches/port-air.patch" }
    }
    Run 'The library build' { cargo build --offline --release -p tf-capi --manifest-path target/port/Cargo.toml --target-dir "$project/target/tf-capi" }
    New-Item -ItemType Directory -Force target/lib | Out-Null
    Copy-Item target/tf-capi/release/tf_characters.dll $lib -Force
    if (Get-Command strip -CommandType Application -ErrorAction Ignore) { strip --strip-debug $lib }
}
# His vehicle and its paint, from the installed settings when there are some: the pieces on the robot are cut from the same one.
$looks = foreach ($c in $Characters) {
    # BumbleBee's have no name before them.
    $who = if ($c -eq 'BumbleBee') { '' } else { "$($c.ToLower())_" }
    $look = @{}
    foreach ($ini in 'config/config.ini', "$GtaRoot/GtaTransformers/config.ini") {
        if (-not (Test-Path -LiteralPath $ini)) { continue }
        $text = Get-Content -LiteralPath $ini -Raw
        if ($text -match "(?m)^\s*${who}car\s*=\s*(\w+)") { $look.car = $Matches[1] }
        foreach ($k in 'paint', 'stripes') { if ($text -match "(?m)^\s*$who$k\s*=\s*(\d+)[ ,]+(\d+)[ ,]+(\d+)") { $look[$k] = "$($Matches[1]),$($Matches[2]),$($Matches[3])" } }
    }
    if ($look.car -and $look.car -ne 'none' -and $look.paint -and $look.stripes) { "${c}=$($look.car):$($look.paint):$($look.stripes)" }
}
Run 'The tools' { cargo build --offline -p tf-host --bins }
foreach ($c in $Characters) { Run "Exporting $c" { & target/debug/tf-export.exe "$project/$lib" target/cache $c "target/parts/$c" }; Run "The poses of $c" { & target/debug/tf-poses.exe "$project/$lib" "$project/target/cache" $c "target/parts/$c/poses.json" } }
Run 'The plugin' { cargo build --offline --release -p gta-transformers --features asi }
$tool = 'target/part-pack/bin/PartPack.dll'
Run 'The pack tool' { dotnet build tools/part-pack/PartPack.csproj -c Release --nologo -v quiet "-p:CodeWalkerRoot=$($Paths.codewalker)" }
Run 'Reading the game''s list of packs' { dotnet $tool --dlclist $GtaRoot target/dlclist.xml }
Run 'The pack' { dotnet $tool --build target/pack target/dlclist.xml @($Characters | ForEach-Object { "target/parts/$_" }) @(if ($looks) { @('--car', $GtaRoot, 'tools/part-pack/kits') + @($looks) }) }
(Get-Item "$GtaRoot/GTA5_Enhanced.exe").VersionInfo.FileVersion | Set-Content target/pack/game-version.txt
'Built. Next: scripts/Install.ps1'
