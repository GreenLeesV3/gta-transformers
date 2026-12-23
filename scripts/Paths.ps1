# Where everything is. Order: local.json in the project's folder, then the usual place. The scripts' own parameters beat both.
# local.json is yours and never committed, for example: { "gta": "D:/Steam/steamapps/common/Grand Theft Auto V Enhanced" }
$project = Split-Path $PSScriptRoot -Parent
$Paths = [ordered]@{
    gta        = 'C:/Program Files (x86)/Steam/steamapps/common/Grand Theft Auto V Enhanced'
    # Fetched by scripts/Get-Tools.ps1.
    port       = "$project/vendor/tf2007-characters"
    codewalker = "$project/vendor/CodeWalker"
    natives    = "$project/vendor/gta5-nativedb-data/natives.json"
    rageOpenV  = "$project/vendor/RageOpenV/BUILD/BIN/Release/RageOpenV.asi"
    # Unpacked by you: see docs/INSTALL.md.
    scriptHook = "$project/vendor/ScriptHookV/bin"
    sdk        = "$project/vendor/ScriptHookV_SDK"
    # Made by scripts/Export-World.ps1. The mod reads it while you play.
    map        = "$project/data/world-map"
    # Optional, yours: a zip or a folder with lines for his radio voice (docs/VOICE.md).
    voice      = "$project/data/voice"
}
if (Test-Path -LiteralPath "$project/local.json") {
    $own = Get-Content -LiteralPath "$project/local.json" -Raw | ConvertFrom-Json
    foreach ($p in $own.PSObject.Properties) {
        if (-not $Paths.Contains($p.Name)) { throw "local.json: '$($p.Name)' is not one of: $($Paths.Keys -join ', ')" }
        $Paths[$p.Name] = $p.Value
    }
}
