# The licences of everything inside the released program that others wrote: every crate, the font and the Rust standard
# library. Most of them ask that their text goes along with the program. Reads only what is on this computer.
#
#   powershell -ExecutionPolicy Bypass -File tools\licences.ps1 <the file to write>
#
# It stops when a crate has no licence text, or one this project has not looked at, so that a new dependency cannot slip
# into a release unseen. Started by tools\release.ps1.
#
# This file is ASCII on purpose: Windows PowerShell 5.1 reads a script without a byte order mark as ANSI.
param([Parameter(Mandatory)][string]$Out)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$Out = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Out)
Set-Location $root
# What cargo writes is UTF-8.
[Console]::OutputEncoding = New-Object Text.UTF8Encoding $false

# The licences that may be passed on inside a GPL-3.0 program.
$accepted = 'MIT', 'MIT-0', 'Apache-2.0', 'Unlicense', 'Unicode-3.0', 'MPL-2.0', 'Zlib', 'BSD-2-Clause', 'BSD-3-Clause',
    'CC0-1.0', '0BSD', 'ISC', 'OFL-1.1', 'BSL-1.0'

# One accepted licence is enough where the author gives a choice; every one of them where all apply.
function Assert-Known([string]$name, [string]$licence) {
    foreach ($side in ($licence -replace '[()]', ' ') -split '\s+AND\s+') {
        $choices = $side -split '\s+OR\s+|/' | ForEach-Object { ($_ -replace '\s+WITH\s+.*').Trim() }
        if (-not ($choices | Where-Object { $accepted -ccontains $_ })) {
            throw "$name is under `"$licence`", which tools\licences.ps1 does not know: look at it before a release"
        }
    }
}

function Read-Text([string]$file) {
    [IO.File]::ReadAllText($file).Replace("`r`n", "`n").Trim()
}

function Get-Texts([string]$folder) {
    Get-ChildItem $folder -File | Where-Object {
        $_.Name -match '^(licen[sc]e|copying|notice|unlicense|copyright)' -and $_.Name -notmatch '\.(rs|html|toml|spdx)$'
    } | Sort-Object Name | ForEach-Object { Read-Text $_.FullName } | Where-Object { $_ }
}

$said = cargo metadata --format-version 1 --filter-platform x86_64-pc-windows-msvc --locked --offline
if ($LASTEXITCODE) { throw 'cargo did not say what the program is made of' }
$meta = $said | ConvertFrom-Json
$packages = @{}
foreach ($package in $meta.packages) { $packages[$package.id] = $package }
$nodes = @{}
foreach ($node in $meta.resolve.nodes) { $nodes[$node.id] = $node }

# What the program is linked with; not what only builds or tests it.
$app = $meta.packages | Where-Object { $_.name -eq 'myelin-app' }
if (-not $app) { throw 'no myelin-app in the workspace' }
$reached = New-Object Collections.Generic.HashSet[string]
$queue = New-Object Collections.Queue
$queue.Enqueue($app.id)
while ($queue.Count) {
    $id = $queue.Dequeue()
    if (-not $reached.Add($id)) { continue }
    foreach ($dep in $nodes[$id].deps) {
        if ($dep.dep_kinds | Where-Object { $null -eq $_.kind }) { $queue.Enqueue($dep.pkg) }
    }
}

$parts = @()
foreach ($id in $reached) {
    $package = $packages[$id]
    if (-not $package.source) { continue }   # our own
    $name = "$($package.name) $($package.version)"
    Assert-Known $name $package.license
    $folder = Split-Path -Parent $package.manifest_path
    $texts = @(Get-Texts $folder)
    # The library in C that this crate brings has its own.
    if ($package.name -eq 'hidapi') { $texts += @(Get-Texts "$folder\etc\hidapi") }
    if (-not $texts) { throw "$name ($($package.license)) has no licence text in its package" }
    $parts += [pscustomobject]@{ Name = $name; Licence = $package.license; Texts = $texts }
}
if ($parts.Count -lt 10) { throw "only $($parts.Count) crates were found: the list of cargo was not understood" }

$fonts = "$root\crates\app\fonts"
foreach ($file in Get-ChildItem $fonts -Filter *.ttf) {
    if ($file.Name -notlike 'JetBrainsMonoNL-*') { throw "$($file.Name): a font whose licence nobody has looked at" }
}
$parts += [pscustomobject]@{
    Name = 'JetBrains Mono, the font'; Licence = 'OFL-1.1'; Texts = @(Read-Text "$fonts\LICENSE-JetBrainsMono.txt")
}

$rust = Join-Path (rustc --print sysroot).Trim() 'share\doc\rust\licenses'
$texts = @('MIT.txt', 'Apache-2.0.txt' | ForEach-Object { Join-Path $rust $_ } | Where-Object { Test-Path $_ } |
    ForEach-Object { Read-Text $_ })
if ($texts.Count -ne 2) { throw "the licences of the Rust standard library are not in ${rust}: rustup component add rust-docs" }
$parts += [pscustomobject]@{
    Name = 'The Rust standard library, Copyright (c) The Rust Project Contributors'
    Licence = 'MIT OR Apache-2.0'; Texts = $texts
}

# Each text once, under the names of everything that comes with it.
$parts = $parts | Sort-Object Name
$byText = New-Object Collections.Specialized.OrderedDictionary ([StringComparer]::Ordinal)
foreach ($part in $parts) {
    foreach ($text in $part.Texts) {
        if (-not $byText.Contains($text)) { $byText[$text] = @() }
        if ($byText[$text] -notcontains $part.Name) { $byText[$text] += $part.Name }
    }
}
$line = '-' * 100
$lines = @(
    'Myelin Mouse is free software under the GPL-3.0 (LICENSE.txt). It contains the work of others, listed here with their'
    'licences. The source code of each crate is published under its name on crates.io, that of the font at'
    'https://github.com/JetBrains/JetBrainsMono.'
    ''
)
$lines += $parts | ForEach-Object { "  $($_.Name): $($_.Licence)" }
$lines += ''
foreach ($text in $byText.Keys) { $lines += @($line) + $byText[$text] + @($line, '', $text, '') }
[IO.File]::WriteAllText($Out, ($lines -join "`n").Replace("`n", "`r`n"), (New-Object Text.UTF8Encoding $false))
Write-Host "$($parts.Count) parts, $($byText.Count) texts: $Out"
