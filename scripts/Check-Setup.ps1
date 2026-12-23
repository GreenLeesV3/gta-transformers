# Says whether this computer is ready to build and run the mod. Changes nothing.
. "$PSScriptRoot/Paths.ps1"
$problems = 0
function Check([bool]$good, [string]$what, [string]$fix) {
    if ($good) { "  ok    $what" } else { $script:problems++; "  FAIL  $what"; "        $fix" }
}
function Has([string]$name) { [bool](Get-Command $name -CommandType Application -ErrorAction Ignore) }
'Tools'
Check ($PSVersionTable.PSVersion.Major -ge 7) "PowerShell $($PSVersionTable.PSVersion)" 'winget install Microsoft.PowerShell, then start pwsh'
Check (Has git) 'Git' 'winget install Git.Git'
Check (Has cargo) 'Rust' 'winget install Rustlang.Rustup'
Check (Has cmake) 'CMake' 'winget install Kitware.CMake'
Check ((Has dotnet) -and [bool](dotnet --list-sdks | Where-Object { [int]($_ -split '\.')[0] -ge 8 })) '.NET SDK 8 or newer' 'winget install Microsoft.DotNet.SDK.8'
$where = "${env:ProgramFiles(x86)}/Microsoft Visual Studio/Installer/vswhere.exe"
Check ((Test-Path $where) -and [bool](& $where -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath)) 'Visual C++ build tools' 'Install the Visual Studio Build Tools with "Desktop development with C++"'
'Downloads'
Check (Test-Path "$($Paths.port)/crates/tf-capi") 'tf2007-characters' 'scripts/Get-Tools.ps1'
Check (Test-Path "$($Paths.codewalker)/CodeWalker.Core") 'CodeWalker' 'scripts/Get-Tools.ps1'
Check (Test-Path $Paths.natives) 'the list of GTA''s script functions' 'scripts/Get-Tools.ps1'
Check (Test-Path $Paths.rageOpenV) 'RageOpenV' 'scripts/Get-Tools.ps1'
Check ((Test-Path "$($Paths.sdk)/inc/main.h") -and (Test-Path "$($Paths.sdk)/lib/ScriptHookV.lib")) 'ScriptHookV SDK' "Unpack it so that this is there: $($Paths.sdk)/inc/main.h (docs/INSTALL.md)"
Check (-not @('ScriptHookV.dll', 'dinput8.dll', 'xinput1_4.dll', 'args.txt' | Where-Object { -not (Test-Path "$($Paths.scriptHook)/$_") })) 'ScriptHookV' "Unpack it so that this is there: $($Paths.scriptHook)/ScriptHookV.dll (docs/INSTALL.md)"
'Games'
$exe = "$($Paths.gta)/GTA5_Enhanced.exe"
Check (Test-Path $exe) "GTA V Enhanced $(if (Test-Path $exe) { (Get-Item $exe).VersionInfo.FileVersion })" 'Put its folder in local.json: { "gta": "D:/..." }'
$tf = $env:TF_GAME_DIR ? $env:TF_GAME_DIR : 'C:/Program Files (x86)/Activision/Transformers - The Game'
$there = Test-Path "$tf/Transformers.exe"
Check $there 'Transformers: The Game' 'Set TF_GAME_DIR to its folder (docs/INSTALL.md)'
if ($there) { Check ((Get-FileHash "$tf/Transformers.exe").Hash -eq '5AA3BD490F5B97F614A154FDCA98CAE845BB62C783C48E56042F19AC14AEEFD0') 'its supported version' 'Another release: see the INSTALL page of tf2007-characters' }
Check (Test-Path "$($Paths.map)/scene.json") 'GTA''s collision map' 'scripts/Export-World.ps1'
'Computer'
$free = (Get-CimInstance Win32_OperatingSystem).FreePhysicalMemory / 1MB
Check ($free -ge 3) ('{0:N1} GB of memory free' -f $free) 'Close other programs: the first build needs 3 GB'
$disk = (Get-Item $project).PSDrive.Free / 1GB
Check ($disk -ge 12 -or (Test-Path "$project/target/lib")) ('{0:N0} GB of disk free' -f $disk) 'About 12 GB are needed'
if ($problems) { "$problems to fix."; exit 1 }
'Ready. Next: scripts/Build.ps1'
exit 0
