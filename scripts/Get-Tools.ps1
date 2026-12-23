# Downloads what the build needs into vendor/, each at the revision this mod was made with, and builds the pack loader.
# Nothing is installed on your computer, and nothing here comes from a game. ScriptHookV you get yourself: docs/INSTALL.md.
param([string]$Only)
$ErrorActionPreference = 'Stop'
$project = Split-Path $PSScriptRoot -Parent
Set-Location $project
function Run([string]$what, [scriptblock]$do) { & $do; if ($LASTEXITCODE) { throw "$what failed." } }
$sources = @(
    @{ Folder = 'tf2007-characters'; Url = 'https://github.com/GreenLeesV3/tf2007-characters.git'; Revision = '54f2e4c4973aa8d404caae29b0334e7680592974' }
    @{ Folder = 'CodeWalker'; Url = 'https://github.com/dexyfex/CodeWalker.git'; Revision = '485d56bec00262ed7fa472261cce7bbc6202b96e' }
    @{ Folder = 'gta5-nativedb-data'; Url = 'https://github.com/alloc8or/gta5-nativedb-data.git'; Revision = '424fb51b089049a9fbcebcc641500b1d44d255b4' }
    @{ Folder = 'RageOpenV'; Url = 'https://github.com/Chiheb-Bacha/RageOpenV.git'; Revision = 'f742117a5e8ccc359bf3b4644c6bce7dad77cc7a'; Patch = 'patches/RageOpenV.patch' }
)
if ($Only) { $sources = $sources | Where-Object Folder -eq $Only; if (-not $sources) { throw "There is no $Only." } }
foreach ($s in $sources) {
    $folder = "vendor/$($s.Folder)"
    if (Test-Path -LiteralPath "$folder/.fetched") { "There already: $($s.Folder)"; continue }
    if (Test-Path -LiteralPath $folder) { throw "$folder is there but not complete. Delete it and start again." }
    "Fetching $($s.Folder)"
    New-Item -ItemType Directory -Force $folder | Out-Null
    Run "Fetching $($s.Folder)" { git -C $folder init -q; git -C $folder remote add origin $s.Url; git -C $folder fetch -q --depth 1 origin $s.Revision; if (-not $LASTEXITCODE) { git -C $folder -c advice.detachedHead=false checkout -q FETCH_HEAD } }
    if (Test-Path -LiteralPath "$folder/.gitmodules") { Run "The parts of $($s.Folder)" { git -C $folder submodule --quiet update --init --depth 1 } }
    if ($s.Patch) { Run "The patch for $($s.Folder)" { git -C $folder apply --whitespace=nowarn --ignore-whitespace "$project/$($s.Patch)" } }
    New-Item -ItemType File "$folder/.fetched" | Out-Null
}
if ($Only) { return }
if (-not (Test-Path -LiteralPath 'vendor/RageOpenV/BUILD/BIN/Release/RageOpenV.asi')) {
    New-Item -ItemType Directory -Force target | Out-Null; 'Building RageOpenV (what it says: target/rageopenv-build.txt)'
    Run 'RageOpenV' { cmake -S vendor/RageOpenV -B vendor/RageOpenV/BUILD '-DCMAKE_POLICY_VERSION_MINIMUM=3.5' | Out-Null; if (-not $LASTEXITCODE) { cmake --build vendor/RageOpenV/BUILD --config Release | Out-File target/rageopenv-build.txt } }
}
'Fetching the Rust libraries'
Run 'The Rust libraries' { cargo fetch --quiet --locked; if (-not $LASTEXITCODE) { cargo fetch --quiet --locked --manifest-path vendor/tf2007-characters/Cargo.toml } }
'Done. Next: scripts/Check-Setup.ps1'
