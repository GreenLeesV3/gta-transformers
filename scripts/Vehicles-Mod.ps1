# Puts "All MP Vehicles in SP" and the script loader it needs into GTA V Enhanced; -Uninstall takes both out again.
# Neither is ours and neither is in this repository: see THIRD-PARTY-NOTICES.md for where they come from.
param(
    # Unpacked downloads: the vehicle mod, and ScriptHookVDotNet Enhanced.
    [string]$Mod, [string]$Loader,
    [string]$GtaRoot,
    [switch]$Uninstall
)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/Paths.ps1"
if (-not $GtaRoot) { $GtaRoot = $Paths.gta }
if (-not (Test-Path -LiteralPath "$GtaRoot/GTA5_Enhanced.exe")) { throw "$GtaRoot is not GTA V Enhanced." }
if (Get-Process -Name GTA5_Enhanced, GTA5_Enhanced_BE -ErrorAction SilentlyContinue) { throw 'Close GTA V first.' }
$manifest = "$GtaRoot/GtaTransformers-vehicles-mod.json"
if ($Uninstall) {
    if (-not (Test-Path -LiteralPath $manifest)) { 'Nothing to remove: the vehicle mod is not installed by this script.'; return }
    foreach ($f in (Get-Content -LiteralPath $manifest -Raw | ConvertFrom-Json)) {
        $path = "$GtaRoot/$($f.Name)"
        if (-not (Test-Path -LiteralPath $path)) { continue }
        # Its settings are text and may have been changed; anything else that differs is not ours any more.
        if ((Get-FileHash -LiteralPath $path).Hash -eq $f.Sha256 -or $path -match '\.(ini|txt)$') { Remove-Item -LiteralPath $path -Force } else { "Left in place, because it was changed since: $($f.Name)" }
    }
    Remove-Item -LiteralPath "$GtaRoot/ScriptHookVDotNet.log", $manifest -Force -ErrorAction Ignore
    if ((Test-Path -LiteralPath "$GtaRoot/scripts") -and -not (Get-ChildItem -LiteralPath "$GtaRoot/scripts" -Force)) { Remove-Item -LiteralPath "$GtaRoot/scripts" }
    'Removed.'
    return
}
$files = [ordered]@{}
foreach ($n in 'ScriptHookVDotNet.asi', 'ScriptHookVDotNet.ini', 'ScriptHookVDotNet2.dll', 'ScriptHookVDotNet3.dll', 'MinHook.x64.dll') { $files[$n] = Join-Path $Loader $n }
foreach ($n in 'All MP Vehicles in SP.dll', 'AllMpVehiclesInSp.ini', 'NewVehiclesList.txt', 'mp_blacklist.txt') { $files["scripts/$n"] = Join-Path $Mod "scripts/$n" }
foreach ($s in $files.Values) { if (-not (Test-Path -LiteralPath $s)) { throw "Missing: $s" } }
$earlier = @{}
if (Test-Path -LiteralPath $manifest) { Get-Content -LiteralPath $manifest -Raw | ConvertFrom-Json | ForEach-Object { $earlier[$_.Name] = 1 } }
foreach ($n in $files.Keys) { if ((Test-Path -LiteralPath "$GtaRoot/$n") -and -not $earlier[$n]) { throw "$n is there already and did not come from here; nothing was changed." } }
@($files.GetEnumerator() | ForEach-Object { [ordered]@{ Name = $_.Key; Sha256 = (Get-FileHash -LiteralPath $_.Value).Hash } }) | ConvertTo-Json | Set-Content -LiteralPath $manifest
New-Item -ItemType Directory -Force "$GtaRoot/scripts" | Out-Null
foreach ($n in $files.Keys) { Copy-Item -LiteralPath $files[$n] -Destination "$GtaRoot/$n" -Force }
"Installed: $($files.Count) files. To remove them: scripts/Vehicles-Mod.ps1 -Uninstall"
