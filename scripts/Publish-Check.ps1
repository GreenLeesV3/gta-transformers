# Looks through what would be published, all commits of the branch included: no game files, nothing private.
param([string]$Branch = 'HEAD')
$ErrorActionPreference = 'Stop'
Set-Location (Split-Path $PSScriptRoot -Parent)
$bad = [Collections.Generic.List[string]]::new()
$objects = git rev-list --objects $Branch | git cat-file '--batch-check=%(objecttype) %(objectname) %(objectsize) %(rest)' | Where-Object { $_ -match '^blob ' }
if (-not $objects) { throw 'Nothing was looked at.' }
foreach ($o in $objects) {
    $null, $id, $size, $name = $o -split ' ', 4
    # His radio lines: short, and sounds only.
    if ($name -match '^voice/\w+/audio/[\w/]+\.wav$' -and [int]$size -le 500KB) { continue }
    if ($name -match '\.(rpf|y[a-z]{2,3}|dds|gcol|jsonl|dat|ghg|gsc|asi|dll|exe|lib|pdb|bin|bmp|png|jpe?g|mp4|wav|ogg|zip|7z|log|dmp)$' -and $name -notmatch '\.(yml|yaml)$') { $bad.Add("$name`: a kind of file that does not belong here") }
    if ([int]$size -gt 200KB) { $bad.Add("$name`: $size bytes, too large for something written by hand") }
}
$private = '[A-Za-z0-9._%+-]+@(?!users\.noreply\.github\.com|anthropic\.com)[A-Za-z0-9-]+\.(com|net|org|de|io)\b|[A-Za-z]:[\\/]+Users[\\/]+\w|(gh[pousr]_|github_pat_)\w{20}'
foreach ($c in git rev-list $Branch) {
    git grep -n -I -P -e $private $c -- | ForEach-Object { $bad.Add("private? $_") }
    $who = git show -s '--format=%ae %ce' $c
    if (($who -split ' ') -notmatch 'noreply(@|\.github\.com)' ) { $bad.Add("$($c.Substring(0, 7)): written with a private address") }
}
if ($bad.Count) { $bad | Sort-Object -Unique; throw "$($bad.Count) things to look at. Nothing should be published." }
"Fine: $($objects.Count) files in $((git rev-list $Branch).Count) commits."
