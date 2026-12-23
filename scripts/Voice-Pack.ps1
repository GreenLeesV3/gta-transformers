# Puts a voice pack (a folder or a zip, see docs/VOICE.md) into a GtaTransformers folder. Only its list and its WAV files are taken.
param([Parameter(Mandatory)][string]$From, [Parameter(Mandatory)][string]$To, [string]$Character = 'BumbleBee')
$ErrorActionPreference = 'Stop'
$target = [IO.Path]::GetFullPath((Join-Path $To "voice/$Character"))
$zipped = Test-Path -LiteralPath $From -PathType Leaf
$list = if ($zipped) { $From } else { Join-Path $From 'manifest.json' }
if (-not (Test-Path -LiteralPath $list)) { throw "No voice pack: $list is missing." }
$is = (Get-FileHash -LiteralPath $list -Algorithm SHA256).Hash
# In a folder a sound can change without its list.
if (-not $zipped) { $all = Get-ChildItem -LiteralPath $From -Recurse -File; $is += " $(($all | Measure-Object Length -Sum).Sum) $(($all.LastWriteTimeUtc | Measure-Object -Maximum).Maximum.Ticks)" }
$mark = Join-Path $target 'source.txt'
if ((Get-Content -LiteralPath $mark -ErrorAction Ignore) -eq $is) { return "The voice pack is there already." }
# An older pack makes way as a whole.
if (Test-Path -LiteralPath $target) { Remove-Item -LiteralPath $target -Recurse -Force }
New-Item -ItemType Directory -Force $target | Out-Null
$count = 0
function Wanted([string]$name) { $name -eq 'manifest.json' -or ($name -match '^[\w\- ./]+\.wav$' -and $name -notmatch '\.\.|^/') }
if ($zipped) {
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $zip = [IO.Compression.ZipFile]::OpenRead((Resolve-Path -LiteralPath $From).Path)
    try {
        foreach ($e in $zip.Entries) {
            $name = $e.FullName -replace '\\', '/'
            if (-not (Wanted $name)) { continue }
            $path = [IO.Path]::GetFullPath((Join-Path $target $name))
            if (-not $path.StartsWith($target + [IO.Path]::DirectorySeparatorChar)) { throw "$name lies outside the pack." }
            New-Item -ItemType Directory -Force (Split-Path $path) | Out-Null
            [IO.Compression.ZipFileExtensions]::ExtractToFile($e, $path, $true)
            $count++
        }
    } finally { $zip.Dispose() }
} else {
    $root = (Resolve-Path -LiteralPath $From).Path
    foreach ($f in Get-ChildItem -LiteralPath $root -Recurse -File) {
        $name = $f.FullName.Substring($root.Length + 1) -replace '\\', '/'
        if (-not (Wanted $name)) { continue }
        $path = Join-Path $target $name
        New-Item -ItemType Directory -Force (Split-Path $path) | Out-Null
        Copy-Item -LiteralPath $f.FullName -Destination $path
        $count++
    }
}
if (-not (Test-Path -LiteralPath (Join-Path $target 'manifest.json'))) { Remove-Item -LiteralPath $target -Recurse -Force; throw "$From has no manifest.json." }
# Last, so that a half-finished copy is made again.
Set-Content -LiteralPath $mark $is
"Voice pack: $($count - 1) lines for $Character."
