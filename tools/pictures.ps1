# Draws the pictures of README.md anew, from this state, into docs. Needed when what they show has changed.
#
#   powershell -ExecutionPolicy Bypass -File tools\pictures.ps1
#
# Nothing of it is seen: crates\app\tests\pictures.rs opens the program on a desktop of its own, with the recorded mouse.
#
# This file is ASCII on purpose: Windows PowerShell 5.1 reads a script without a byte order mark as ANSI.
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root
Add-Type -AssemblyName System.Drawing

$drawn = "$root\target\pictures"
New-Item -ItemType Directory -Force $drawn | Out-Null
Remove-Item "$drawn\*.bmp"
$before = $env:MYELIN_PICTURES
$env:MYELIN_PICTURES = $drawn
try { cargo test --locked -p myelin-app --features recorded --test pictures } finally { $env:MYELIN_PICTURES = $before }
if ($LASTEXITCODE) { exit 1 }
foreach ($file in Get-ChildItem $drawn -Filter *.bmp) {
    $picture = New-Object Drawing.Bitmap $file.FullName
    # Around a window Windows has a black edge in such a picture, where on a screen one sees through it.
    $edge = 0
    while ($picture.GetPixel($edge, [int]($picture.Height / 2)).ToArgb() -eq -16777216) { $edge++ }
    $part = New-Object Drawing.Rectangle $edge, 0, ($picture.Width - 2 * $edge), ($picture.Height - $edge)
    $cut = $picture.Clone($part, [Drawing.Imaging.PixelFormat]::Format24bppRgb)
    $cut.Save("$root\docs\$($file.BaseName).png", [Drawing.Imaging.ImageFormat]::Png)
    $cut.Dispose()
    $picture.Dispose()
    "docs\$($file.BaseName).png"
}
Remove-Item -Recurse $drawn
