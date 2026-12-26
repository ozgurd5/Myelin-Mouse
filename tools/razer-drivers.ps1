# Razer's drivers on this computer (FEATURES.md, X5; DISCOVERY.md): list them, back them up, remove them,
# and install them back from the backup. Myelin Mouse talks to the mouse through Windows' own HID driver; this is how to
# try that it still does once Razer's are gone, and how to undo it. Everything runs locally.
#
#   powershell -ExecutionPolicy Bypass -File tools\razer-drivers.ps1 -List
#   powershell -ExecutionPolicy Bypass -File tools\razer-drivers.ps1 -Backup  [-To <folder>]
#   powershell -ExecutionPolicy Bypass -File tools\razer-drivers.ps1 -Remove  [-To <folder>]   (as administrator)
#   powershell -ExecutionPolicy Bypass -File tools\razer-drivers.ps1 -Restore [-To <folder>]   (as administrator)
#
# Only driver packages whose provider is "Razer Inc" are touched. -Remove refuses to run without a backup in the folder
# that holds every package it would remove. Windows uses its own drivers for the mouse once Razer's are gone; restart
# the computer after removing or restoring, so every device picks up the change. Razer Synapse, if it is still
# installed, may install its drivers again when it starts.
#
# This file is ASCII on purpose: Windows PowerShell 5.1 reads a script without a byte order mark as ANSI.
param([switch]$List, [switch]$Backup, [switch]$Remove, [switch]$Restore, [string]$To = "$env:USERPROFILE\Razer driver backup")

$ErrorActionPreference = 'Stop'

function Get-RazerPackages {
    $blocks = ((pnputil /enum-drivers) -join "`n") -split "`n\s*`n"
    foreach ($block in $blocks) {
        if ($block -notmatch 'Provider Name:\s*Razer Inc') { continue }
        [pscustomobject]@{
            Published = [regex]::Match($block, 'Published Name:\s*(\S+)').Groups[1].Value
            Original  = [regex]::Match($block, 'Original Name:\s*(\S+)').Groups[1].Value
            Class     = [regex]::Match($block, 'Class Name:\s*(.+)').Groups[1].Value.Trim()
        }
    }
}

function Assert-Admin {
    $me = New-Object Security.Principal.WindowsPrincipal([Security.Principal.WindowsIdentity]::GetCurrent())
    if (-not $me.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
        throw 'run this from a PowerShell opened as administrator'
    }
}

$packages = @(Get-RazerPackages)

if ($List -or -not ($Backup -or $Remove -or $Restore)) {
    $packages | Format-Table -AutoSize
    # The state comes from the service manager: the WMI driver list can say "Stopped" for a driver that runs.
    Get-CimInstance Win32_SystemDriver | Where-Object { $_.Name -like 'Rz*' } | ForEach-Object {
        $state = ((sc.exe query $_.Name) -join "`n") -replace '(?s).*STATE\s*:\s*\d+\s+(\w+).*', '$1'
        [pscustomobject]@{ Name = $_.Name; State = $state; StartMode = $_.StartMode; File = $_.PathName }
    } | Format-Table -AutoSize
    return
}

if ($Remove -or $Restore) { Assert-Admin }

if ($Backup) {
    # pnputil exports only into a folder that exists already; it needs no administrator.
    foreach ($p in $packages) {
        Write-Host "backing up $($p.Original) ($($p.Published))"
        New-Item -ItemType Directory -Force "$To\$($p.Original)" | Out-Null
        $said = pnputil /export-driver $p.Published "$To\$($p.Original)"
        if ($LASTEXITCODE -ne 0) { throw "could not back up $($p.Published): $($said -join ' ')" }
    }
    $packages | Export-Csv "$To\packages.csv" -NoTypeInformation
    Write-Host "$($packages.Count) packages backed up to $To"
}

if ($Remove) {
    foreach ($p in $packages) {
        if (-not (Test-Path "$To\$($p.Original)\$($p.Original)")) { throw "no backup of $($p.Original) in $To; run -Backup first" }
    }
    foreach ($p in $packages) {
        Write-Host "removing $($p.Original) ($($p.Published))"
        pnputil /delete-driver $p.Published /uninstall /force | Out-Null
        if ($LASTEXITCODE -ne 0) { Write-Host "  pnputil said $LASTEXITCODE for $($p.Published)" }
    }
    Write-Host 'done; restart the computer, then try the mouse and Myelin Mouse'
}

if ($Restore) {
    if (-not (Test-Path $To)) { throw "no backup folder at $To" }
    pnputil /add-driver "$To\*.inf" /subdirs /install
    Write-Host 'done; restart the computer'
}
