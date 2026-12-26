# The release build: the program as it is given out, looked at, with its font and licences in dist\MyelinMouse.
# installer\build.cmd starts it and packs the folder into the setup. Everything runs on this computer.
#
#   powershell -ExecutionPolicy Bypass -File tools\release.ps1
#       -Look <file.exe>    only looks at a program that is there: may it be given out?
#
# This file is ASCII on purpose: Windows PowerShell 5.1 reads a script without a byte order mark as ANSI.
param([string]$Look = '')

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root
$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { "$env:USERPROFILE\.cargo" }
$sysroot = (rustc --print sysroot).Trim()

# The one place of the version. The program, its setup and the command line have it from there.
$manifest = [IO.File]::ReadAllText("$root\Cargo.toml")
if ($manifest -notmatch '(?s)\[workspace\.package\]\s+version = "([^"]+)"') { throw 'Cargo.toml names no version' }
$version = $Matches[1]

function Invoke-Step([string]$name, [scriptblock]$body) {
    Write-Host "== $name" -ForegroundColor Cyan
    $global:LASTEXITCODE = 0
    & $body
    if ($LASTEXITCODE) { throw "FAILED: $name (exit $LASTEXITCODE)" }
}

# Everything that keeps a program from being given out, one line each.
function Find-Faults([string]$file) {
    # A text stands in a program as single bytes or as UTF-16, which may begin at an odd place.
    $bytes = [IO.File]::ReadAllBytes($file)
    $texts = [Text.Encoding]::ASCII.GetString($bytes), [Text.Encoding]::Unicode.GetString($bytes),
        [Text.Encoding]::Unicode.GetString($bytes, 1, $bytes.Length - 1)
    $has = { param($what) [bool]($texts | Where-Object { $_.IndexOf($what, [StringComparison]::OrdinalIgnoreCase) -ge 0 }) }

    if (& $has 'MYELIN-RECORDED-MOUSE') { 'it holds the recorded mouse of the tests' }
    foreach ($word in 'MYELIN-DEV-FAULTS', 'MYELIN_RECORDED', 'pipe\MyelinMouse', 'Next write', 'makes the next write fail',
        '--own-settings') {
        if (& $has $word) { "it holds something that only builds for development have: $word" }
    }
    # The names of folders end in the user's name.
    foreach ($folder in $env:USERPROFILE, $root, $cargoHome, $sysroot | Select-Object -Unique) {
        foreach ($form in $folder, $folder.Replace('\', '/'), $folder.Replace('\', '\\') | Select-Object -Unique) {
            if (& $has $form) { "it names a folder of this computer: $form" }
        }
    }
    # Libraries are named in single bytes. Those of the C runtime are not part of Windows; the others reach a network.
    foreach ($library in 'vcruntime', 'msvcp', 'ucrtbased', 'ws2_32.dll', 'winhttp.dll', 'wininet.dll', 'urlmon.dll') {
        if ($texts[0].IndexOf($library, [StringComparison]::OrdinalIgnoreCase) -ge 0) { "it needs the library $library" }
    }
    $said = (Get-Item $file).VersionInfo.ProductVersion
    if ($said -ne $version) { "it says that it is version $said, and Cargo.toml says $version" }
}

function Assert-MayBeGivenOut([string]$file) {
    $faults = @(Find-Faults $file)
    if ($faults) {
        Write-Host "FAILED: this program must not be given out:`n  $($faults -join "`n  ")" -ForegroundColor Red
        exit 1
    }
}

if ($Look) {
    Assert-MayBeGivenOut (Resolve-Path $Look).Path
    Write-Host "$Look may be given out: version $version." -ForegroundColor Green
    return
}

$built = "$root\target\release\MyelinMouse.exe"
Invoke-Step "build version $version" {
    # Rust writes the path of every source file into the program, for its error messages, and the linker that of the
    # .pdb: on a developer's computer, their user name. Those folders are replaced by a plain name.
    $flags = "--remap-path-prefix=$cargoHome=cargo", "--remap-path-prefix=$sysroot=rust",
        "--remap-path-prefix=$root=myelin-mouse", '-Clink-arg=/PDBALTPATH:%_PDB%'
    $before = $env:CARGO_ENCODED_RUSTFLAGS
    $env:CARGO_ENCODED_RUSTFLAGS = $flags -join [char]0x1F
    try { cargo build --release --locked -p myelin-app } finally { $env:CARGO_ENCODED_RUSTFLAGS = $before }
}

Invoke-Step 'nothing in it that belongs to development or to this computer' { Assert-MayBeGivenOut $built }

# tools\check.ps1 builds its tests with the fault switch, so it cannot run this one.
Invoke-Step 'a release has no development section' {
    $test = 'a_release_has_no_development_section'
    $said = cargo test --locked -p myelin-app --features recorded --test device $test
    $said | Write-Host
    if (-not $LASTEXITCODE -and -not ($said -match "^test $test \.\.\. ok")) { throw "FAILED: $test did not run" }
}

$dist = "$root\dist\MyelinMouse"
Invoke-Step 'the program, its font and its licences in dist\MyelinMouse' {
    if (Test-Path $dist) { Remove-Item -Recurse -Force $dist }
    New-Item -ItemType Directory -Force "$dist\fonts" | Out-Null
    Copy-Item $built $dist
    Copy-Item "$root\crates\app\fonts\*" "$dist\fonts"
    Copy-Item "$root\LICENSE" "$dist\LICENSE.txt"
    & "$PSScriptRoot\licences.ps1" "$dist\THIRD-PARTY-LICENSES.txt"
}
