# Tries the setup: a first installation, an update while a change is being written to the mouse, the removal, and the font
# that comes and goes with the program.
#
#   powershell -ExecutionPolicy Bypass -File installer\test.ps1
#
# Nothing of it is seen, and nothing of the person at the computer is touched. The setups made here have the program with the
# recorded mouse in them, need no administrator, and have a name of their own everywhere in Windows (setup.iss, Test), also
# for the font.
# crates\app\tests\setup.rs installs them into a temporary folder and takes them out again. What Windows knows of
# Myelin Mouse is the same before and after.
#
# This file is ASCII on purpose: Windows PowerShell 5.1 reads a script without a byte order mark as ANSI.
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

$iscc = $env:ISCC
if (-not $iscc) {
    $folders = "$root\third_party\innosetup", "$env:LocalAppData\Programs\Inno Setup 7", "$env:ProgramFiles\Inno Setup 7",
        "${env:ProgramFiles(x86)}\Inno Setup 7"
    $iscc = $folders | ForEach-Object { "$_\ISCC.exe" } | Where-Object { Test-Path $_ } | Select-Object -First 1
}
if (-not $iscc) { throw 'Inno Setup 7 was not found. Get it from https://jrsoftware.org/isdl.php' }

cargo build --locked -p myelin-app --features recorded
if ($LASTEXITCODE) { exit 1 }

# The program's font under another name of the same length, in its file as well: whoever has the real one in Windows has it
# before and after, and this one can be put there and taken out.
function New-TestFont([string]$style, [string]$folder) {
    $each = [Text.Encoding]::GetEncoding(28591)  # one letter for each byte, both ways
    $font = $each.GetString([IO.File]::ReadAllBytes("$root\crates\app\fonts\JetBrainsMonoNL-$style.ttf"))
    foreach ($name in @('JetBrains Mono NL', 'Myelin Mouse Test'), @('JetBrainsMonoNL', 'MyelinMouseTest')) {
        $from, $to = $name | ForEach-Object { $each.GetString([Text.Encoding]::BigEndianUnicode.GetBytes($_)) }
        if (-not $font.Contains($from)) { throw "FAILED: the font does not say that it is $($name[0])" }
        $font = $font.Replace($from, $to)
    }
    [IO.File]::WriteAllBytes("$folder\MyelinMouseTest-$style.ttf", $each.GetBytes($font))
}

# The newer one has one file more, so an update can be told from no update.
$made = "$root\target\setup-test"
if (Test-Path $made) { Remove-Item -Recurse -Force $made }
foreach ($version in '0.9.0', '1.0.0') {
    $source = "$made\$version"
    New-Item -ItemType Directory -Force "$source\fonts" | Out-Null
    Copy-Item "$root\target\debug\MyelinMouse.exe" $source
    Copy-Item "$root\crates\app\fonts\*" "$source\fonts"
    foreach ($style in 'Regular', 'Bold') { New-TestFont $style "$source\fonts" }
    Copy-Item "$root\LICENSE" "$source\LICENSE.txt"
    if ($version -eq '1.0.0') { [IO.File]::WriteAllText("$source\newer.txt", 'Only in the newer one.') }
    & $iscc /Q /DTest /DPrivileges=lowest "/DVersion=$version" "/DSource=$source" "/O$made" "$PSScriptRoot\setup.iss"
    if ($LASTEXITCODE) { throw "FAILED: the setup $version" }
}
cargo test --locked -p myelin-app --features recorded --test setup -- "$made\MyelinMouseTest-0.9.0-setup.exe" `
    "$made\MyelinMouseTest-1.0.0-setup.exe" "$made\1.0.0"
$failed = $LASTEXITCODE
Remove-Item -Recurse -Force $made
exit $failed
