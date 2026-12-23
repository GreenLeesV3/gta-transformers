# Reads the collision of GTA's map from your own copy of the game into data/world-map (about 2 GB). The game is only read.
param([string]$GtaRoot, [string]$Output, [switch]$Rebuild)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/Paths.ps1"
if (-not $GtaRoot) { $GtaRoot = $Paths.gta }
if (-not $Output) { $Output = $Paths.map }
if (Get-Process -Name GTA5_Enhanced -ErrorAction Ignore) { throw 'Close GTA V first.' }
if ((Test-Path -LiteralPath "$Output/scene.json") -and -not $Rebuild) { "There already: $Output. To make it again: -Rebuild"; return }
dotnet build "$project/tools/world-export/WorldExport.csproj" -c Release --nologo -v quiet "-p:CodeWalkerRoot=$($Paths.codewalker)"
if ($LASTEXITCODE) { throw 'The export tool does not build.' }
$tool = "$project/target/world-export/bin/WorldExport.dll"
dotnet $tool --self-test "$project/target/world-export/test"
if ($LASTEXITCODE) { throw 'The export tool fails its own test.' }
dotnet $tool $GtaRoot $Output
if ($LASTEXITCODE) { throw 'The export failed.' }
$scene = Get-Content -LiteralPath "$Output/scene.json" -Raw | ConvertFrom-Json
$missing = @($scene.assets | Where-Object { -not (Test-Path -LiteralPath "$Output/$($_.file)") }).Count
if ($missing) { throw "$missing files are missing in $Output." }
"$($scene.assets.Count) pieces, $($scene.instances) placements, $($scene.failures.Count) could not be read (17 are normal)."
"Keep $Output`: the mod reads it while you play."
