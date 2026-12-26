# The local check (ARCHITECTURE.md, section 11), run before every commit. Everything runs on this computer; nothing
# here uses a cloud service or spends money. It needs Rust and git, and no mouse.
#
#   powershell -ExecutionPolicy Bypass -File tools\check.ps1
#       -Only <part>        one of: tests, lint, format, text
#       -Compare <old.exe>  is this state slower than an older build, or does it take more?
#       -Hardware           everything, then a trial on your own mouse
#       -Hardware -Only trial   the trial alone, when everything has passed on this very commit and no file has changed
#       -Screen             the program used on your own screen with your own pointer, for a few minutes
#       -WithHands          with -Hardware: at the end the mouse falls asleep and is woken by you, in about four minutes
#
# Its parts run side by side in lanes, with at most two builds at once, and one while memory is short. The first
# part that fails ends the others, and is named with what it said. What each part said stands in target\check.
#
# The programs that the tests start have a recorded mouse in them, and cannot reach a real one. What is built without it,
# to be looked at by clippy, lies in a folder of its own.
#
# -Hardware is the only thing here that reaches a mouse. It changes the one that is attached and puts everything back:
# buttons, wheel and speed are others for a moment each. Leave the mouse alone meanwhile. If it cannot be put back, the
# last lines say where its backup lies and how it goes back.
#
# SIMPLE_STANDARD may name the standard.json of the Simple apps, to compare the design's colors with it.
#
# This file is ASCII on purpose: Windows PowerShell 5.1 reads a script without a byte order mark as ANSI.
param(
    [ValidateSet('', 'tests', 'lint', 'format', 'text', 'trial')][string]$Only = '',
    [string]$Compare = '',
    [switch]$Hardware,
    [switch]$Screen,
    [switch]$WithHands
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root
$said = "$root\target\check"
$lint = "$root\target\lint"
$temp = "$said\temp"
$packages = 'core', 'host', 'cli', 'app'
$with = '--features myelin-core/dev-faults,myelin-host/recorded,myelin-host/dev-faults,myelin-cli/recorded,' +
    'myelin-cli/dev-faults,myelin-app/recorded,myelin-app/dev-faults'
$faults = '--features myelin-core/dev-faults,myelin-host/dev-faults,myelin-cli/dev-faults,myelin-app/dev-faults'
$ours = ($packages | ForEach-Object { "-p myelin-$_" }) -join ' '
$probe = 'tools\discovery\probe\Cargo.toml'
# Test programs that run side by side, how many of them open windows, and how many tests each runs at a time. All windows
# of a computer go through one window manager: with a third such program the screen of whoever works here stands still for
# up to a second again and again, and with more tests in one program too, without being done any sooner.
$atOnce = 4
$withWindows = 2
$testsAtOnce = 3
# The memory that two builds need.
$enoughMB = 3000

# ---- Running parts

$clock = [Diagnostics.Stopwatch]::StartNew()
$running = New-Object Collections.ArrayList

function Get-Time([double]$seconds) {
    '{0}:{1:00}' -f [int][Math]::Floor($seconds / 60), [int][Math]::Floor($seconds % 60)
}

# Starts a command line; what it says goes to files, never to a window.
function Start-Part([string]$name, [string]$lane, [string]$line, [string]$folder = $root) {
    $file = Join-Path $said (($name -replace '[^\w]+', '-') + '.txt')
    $info = New-Object Diagnostics.ProcessStartInfo 'cmd.exe', "/d /s /c `"$line > `"$file`" 2> `"$file.2`"`""
    $info.UseShellExecute = $false
    $info.CreateNoWindow = $true
    $info.WorkingDirectory = $folder
    # Tests have a temporary folder of this check's own, where it shows what they leave behind.
    if ($lane -in 'run', 'windows') { $info.EnvironmentVariables['TEMP'] = $info.EnvironmentVariables['TMP'] = $temp }
    $part = [pscustomobject]@{
        Name = $name; Lane = $lane; File = $file; Begun = $clock.Elapsed.TotalSeconds
        Process = [Diagnostics.Process]::Start($info)
    }
    [void]$running.Add($part)
}

function Read-Said($part) {
    foreach ($file in $part.File, "$($part.File).2") {
        if (Test-Path $file) { [IO.File]::ReadAllLines($file) }
    }
}

# Ends what this script started, with everything below it, by its number.
function Stop-Parts {
    foreach ($part in @($running)) {
        # It may end by itself in this moment; what taskkill says of that must not hide what failed.
        if (-not $part.Process.HasExited) { & cmd.exe /d /c "taskkill /T /F /PID $($part.Process.Id) >nul 2>&1" }
    }
    $running.Clear()
}

function Stop-Failed([string]$name, [string[]]$lines) {
    Stop-Parts
    # What compilers say in between of what they are doing helps nobody here.
    $lines | Where-Object { $_ -notmatch '^\s*(Compiling|Checking|Fresh|Running|Finished)\b|^\{' } |
        Select-Object -Last 60 | ForEach-Object { Write-Host "    $_" }
    Write-Host "FAILED: $name" -ForegroundColor Red
    exit 1
}

# Waits until one of the running parts has ended, tells of it, and gives it back.
function Wait-Part {
    while ($true) {
        foreach ($part in @($running)) {
            if (-not $part.Process.HasExited) { continue }
            $running.Remove($part)
            if ($part.Process.ExitCode -ne 0) { Stop-Failed $part.Name (Read-Said $part) }
            $now = $clock.Elapsed.TotalSeconds
            $note = ''
            if ($part.Lane -in 'run', 'windows') { $note = Get-Count $part }
            Write-Host ('  ok  {0,-44} {1} to {2}  {3}' -f $part.Name, (Get-Time $part.Begun), (Get-Time $now), $note)
            return $part
        }
        Start-Sleep -Milliseconds 60
    }
}

# How many tests ran. A program that ran none, or left one out, says so.
function Get-Count($part) {
    $results = @(Read-Said $part | Select-String '^test result: ok\. (\d+) passed; 0 failed; (\d+) ignored')
    if ($results.Count -eq 0) { Stop-Failed $part.Name @('it ended well and told no result') }
    $passed, $ignored = $results[-1].Matches[0].Groups[1, 2] | ForEach-Object { [int]$_.Value }
    if ($passed -eq 0) { Stop-Failed $part.Name @('no test ran in it') }
    $script:tests += $passed
    if ($ignored) { "$passed tests, $ignored LEFT OUT" } else { "$passed tests" }
}

# ---- The person's own things: only read, before and after

function Get-Theirs {
    $run = Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -ErrorAction SilentlyContinue
    if ($run -and $run.PSObject.Properties['Myelin Mouse']) { "starts with Windows: $($run.'Myelin Mouse')" }
    $path = Join-Path $env:APPDATA 'Myelin Mouse'
    if (Test-Path $path) {
        Get-ChildItem $path -Recurse -File | Sort-Object FullName |
            ForEach-Object { "$($_.FullName) $($_.Length) $($_.LastWriteTimeUtc.Ticks)" }
    }
}

function Assert-TheirsAreAsBefore {
    if (-not @(Compare-Object $theirs @(Get-Theirs)).Count) { return }
    if (Get-Process -Name 'MyelinMouse', 'myelin-mouse' -ErrorAction SilentlyContinue) {
        Write-Host '  the files of the Myelin Mouse that is open have changed: not judged' -ForegroundColor Yellow
    } else {
        throw 'FAILED: the settings, backups or Windows entry of the person at this computer were changed'
    }
}

# ---- What has passed

$passed = "$said\passed.txt"

# The commit that the files here are, or nothing when one of them was changed or added.
function Get-Commit {
    $changed = @(git --no-optional-locks status --porcelain)
    if ($LASTEXITCODE -ne 0) { throw 'FAILED: git does not say which files were changed' }
    if ($changed) { return '' }
    $commit = [string](git rev-parse HEAD)
    if ($LASTEXITCODE -ne 0 -or -not $commit) { throw 'FAILED: git does not say which commit this is' }
    $commit
}

function Assert-AllHasPassed {
    $why = ''
    $commit = Get-Commit
    if (-not $commit) { $why = 'files were changed since the last commit' }
    elseif (-not (Test-Path $passed)) { $why = 'the last whole check did not pass, or files were changed then' }
    elseif ([IO.File]::ReadAllText($passed) -ne $commit) { $why = 'the last whole check passed on another commit' }
    if ($why) { Stop-Failed 'the trial alone' @($why, 'Run it after a whole check, or with one: -Hardware without -Only') }
}

# ---- Text files

function Find-BadText([string[]]$files) {
    $utf8 = New-Object Text.UTF8Encoding $false, $true   # throws on bytes that are not UTF-8
    # The first two characters of a Turkish letter or punctuation mark written as UTF-8 and read as Windows-1252.
    $lead = [string][char]0xC3 + [char]0xC4 + [char]0xC5
    $pattern = '[' + $lead + '][' + [char]0x80 + '-' + [char]0x2FF + [char]0x2000 + '-' + [char]0x20FF + ']|' +
        [char]0xE2 + [char]0x20AC
    foreach ($file in $files) {
        try { $text = $utf8.GetString([IO.File]::ReadAllBytes($file)) } catch { "${file}: not UTF-8"; continue }
        if ($text -notmatch $pattern) { continue }
        $number = 0
        foreach ($line in $text -split "`n") {
            $number += 1
            # A line that describes the fault itself, quoting what it looks like, says so and is allowed.
            if ($line -match $pattern -and $line -notmatch 'encoding fault|double-encoded') {
                "${file}:$number double-encoded text near '$($Matches[0])'"
            }
        }
    }
}

function Test-Text {
    $begun = $clock.Elapsed.TotalSeconds
    # Both kinds of fault are made once, so that it is known that they are found.
    $made = Join-Path $said 'faults'
    New-Item -ItemType Directory -Force $made | Out-Null
    [IO.File]::WriteAllBytes("$made\not.md", [byte[]](0x61, 0xFC, 0x62))
    [IO.File]::WriteAllBytes("$made\twice.md", [byte[]](0xC3, 0x83, 0xC2, 0xBC))
    $found = @(Find-BadText "$made\not.md", "$made\twice.md")
    Remove-Item -Recurse -Force $made
    if ($found.Count -ne 2) { throw 'FAILED: text files: the check does not find the faults it looks for' }

    $kinds = '\.(rs|toml|js|css|html|svg|md|ps1|cmd|iss|rc|manifest)$'
    $files = @(git -c core.quotepath=off ls-files --cached --others --exclude-standard |
        Where-Object { $_ -match $kinds } | ForEach-Object { Join-Path $root $_ } |
        Where-Object { Test-Path -LiteralPath $_ })
    if ($files.Count -lt 50) { throw 'FAILED: text files: git named no files here' }
    $bad = @(Find-BadText $files)
    if ($bad) { Stop-Failed 'text files are UTF-8, with nothing double-encoded' $bad }
    Write-Host ('  ok  {0,-44} {1} to {2}  {3} files' -f 'text files are UTF-8, none encoded twice',
        (Get-Time $begun), (Get-Time $clock.Elapsed.TotalSeconds), $files.Count)
}

# ---- Tests

# What cargo has built, as it tells it: the test programs, each with its name and its folder.
function Get-TestPrograms([string]$file) {
    foreach ($line in [IO.File]::ReadAllLines($file)) {
        if (-not $line.Contains('"executable":"')) { continue }
        $made = $line | ConvertFrom-Json
        if (-not ($made.profile.test -or $made.target.kind -contains 'test')) { continue }
        $folder = Split-Path -Parent $made.manifest_path
        $name = $made.target.name
        if ($made.target.kind -notcontains 'test') { $name = 'inside' }
        [pscustomobject]@{ Name = "$(Split-Path -Leaf $folder): $name"; Program = $made.executable; Folder = $folder }
    }
}

# Cargo leaves out a test file without a word when a feature is missing. So the files are counted here.
function Assert-NoneMissing($programs) {
    foreach ($package in $packages) {
        $manifest = [IO.File]::ReadAllText("$root\crates\$package\Cargo.toml")
        foreach ($file in Get-ChildItem "$root\crates\$package\tests" -Filter *.rs -ErrorAction SilentlyContinue) {
            $name = "${package}: $($file.BaseName)"
            # One that says that it is no test is started by its name.
            if ($manifest -match "name = `"$($file.BaseName)`"[^\[]*(\[[^\]]*\][^\[]*)?\ntest = false") { continue }
            if ($programs.Name -notcontains $name) {
                Stop-Failed "tests of $name" @("$($file.FullName) was not built: a feature or an entry is missing")
            }
        }
    }
}

# ---- The trial on the mouse

# Another program that holds the mouse, or writes to it, would spoil the trial and be spoiled by it.
function Assert-MouseIsFree {
    foreach ($name in 'RazerAppEngine', 'MyelinMouse', 'myelin-mouse') {
        $open = @(Get-Process -Name $name -ErrorAction SilentlyContinue)
        if (-not $open) { continue }
        $why = "$name is running: close it, with its icon beside the clock, and begin again"
        if ($open[0].Path -like '*\target\*') { $why = "tests are running: wait until they have ended, and begin again" }
        Stop-Failed 'the trial on the mouse' (@($why) + @($open | ForEach-Object { "    $($_.Path)" }))
    }
}

# What a trial could not put back, or had no time to: it removes its backup only when the mouse is as it was.
function Assert-NoBackupIsLeft([string[]]$said) {
    $left = @(Get-ChildItem "$root\target\hardware\tmp\backup-*" -Recurse -Filter 'as it was.json' `
        -ErrorAction SilentlyContinue | Sort-Object LastWriteTime)
    if (-not $left) { return }
    Stop-Failed 'the trial on the mouse' ($said + @('the mouse may not be as it was. Wake it, and put it back with:',
        ("    cargo run -p myelin-cli -- restore `"$($left[0].FullName)`" " +
            "--backups `"$($left[0].Directory.FullName)`""),
        "Then remove the folder $($left[0].Directory.FullName)"))
}

function Start-Trial {
    # Everything is built before the mouse is touched.
    $line = "cargo test -q --locked --target-dir `"$root\target\hardware`" -p myelin-app --test trial " +
        '--features dev-faults'
    Start-Part 'build the trial' 'build' "$line --no-run"
    [void](Wait-Part)
    Assert-MouseIsFree
    # It may have lain still while everything was built, and falls asleep by the time since it was moved last.
    Write-Host 'The trial begins: move the mouse once, then leave it alone until you are asked.' -ForegroundColor Yellow
    $env:MYELIN_TRIAL = 'on the real mouse'
    if ($WithHands) { $env:MYELIN_TRIAL_HANDS = '1' }
    try {
        # Its words come here as it says them.
        & cmd.exe /d /c "$line 2>&1" | Write-Host
        $code = $LASTEXITCODE
        Assert-NoBackupIsLeft @()
        if ($code -ne 0) { Stop-Failed 'the trial on the mouse' @() }
    } finally { Remove-Item env:MYELIN_TRIAL, env:MYELIN_TRIAL_HANDS -ErrorAction SilentlyContinue }
}

# ---- The run

$jobs = $env:CARGO_BUILD_JOBS
$threads = $env:RUST_TEST_THREADS
$tests = 0
$done = $false
# Tests that were ended in their middle could not remove theirs.
if (Test-Path $temp) { Remove-Item -Recurse -Force $temp }
New-Item -ItemType Directory -Force $temp | Out-Null
try {
    if (-not $jobs) { $env:CARGO_BUILD_JOBS = '4' }
    if (-not $threads) { $env:RUST_TEST_THREADS = "$testsAtOnce" }

    if ($Compare) {
        $old = (Resolve-Path $Compare).Path
        if ($old -like "$root\target\release\*") {
            throw 'the older build would be overwritten: copy it, with its folder fonts, to another place'
        }
        $run = "cargo test --locked --release -p myelin-app --features recorded --test compare"
        Start-Part 'build this state as a release' 'build' "$run --no-run"
        [void](Wait-Part)
        & cmd.exe /d /c "$run -- `"$old`" `"$root\target\release\MyelinMouse.exe`" 2> `"$said\compare.txt`""
        $code = $LASTEXITCODE
        if ($code -gt 1) { [IO.File]::ReadAllLines("$said\compare.txt") | Select-Object -Last 20 | Write-Host }
        exit $code
    }

    if ($Screen) {
        $line = "cargo test -q --locked -p myelin-app --test seen $($with -replace 'myelin-(core|host|cli)/[a-z-]+,')"
        Start-Part 'build it for the visible screen' 'build' "$line --no-run"
        [void](Wait-Part)
        Write-Host 'It begins: leave the mouse and the keyboard alone until it has ended.' -ForegroundColor Yellow
        $env:MYELIN_SEEN = 'on the visible screen'
        try {
            & cmd.exe /d /c "$line 2>&1" | Write-Host
            exit $LASTEXITCODE
        } finally { Remove-Item env:MYELIN_SEEN -ErrorAction SilentlyContinue }
    }

    if (-not $Hardware) {
        if ($WithHands) { Stop-Failed '-WithHands' @('it belongs to -Hardware') }
        if ($Only -eq 'trial') { Stop-Failed '-Only trial' @('it changes the mouse, so it needs -Hardware too') }
    }
    if ($Hardware) {
        if ($Only -and $Only -ne 'trial') { Stop-Failed '-Hardware' @('of the parts, only "trial" goes with it') }
        if ($Only) { Assert-AllHasPassed }
        Assert-MouseIsFree
        Assert-NoBackupIsLeft @('an earlier trial has left its backup')
    }
    $theirs = @(Get-Theirs)
    $all = -not $Only
    # Only a whole check that ends well writes it again.
    if ($all) {
        Remove-Item $passed -ErrorAction SilentlyContinue
        $commit = Get-Commit
    }
    $free = [int]((Get-CimInstance Win32_OperatingSystem).FreePhysicalMemory / 1024)
    $two = $free -ge $enoughMB
    if ($all -and -not $two) { Write-Host "  $free MB of memory are free: one build at a time" -ForegroundColor Yellow }

    # Name and command line; a lane does its parts one after the other.
    $lintParts = New-Object Collections.Queue
    if ($all -or $Only -eq 'lint') {
        $clippy = "cargo clippy --locked --target-dir `"$lint`""
        $lintParts.Enqueue(@('clippy: tests, with the recorded mouse',
            "$clippy $ours --all-targets $with -- -D warnings"))
        $lintParts.Enqueue(@('clippy: the comparison of builds',
            "$clippy -p myelin-app --test compare --features recorded,dev-faults -- -D warnings"))
        $lintParts.Enqueue(@('clippy: the program on the visible screen',
            "$clippy -p myelin-app --test seen --features recorded,dev-faults -- -D warnings"))
        $lintParts.Enqueue(@('clippy: as released', "$clippy $ours -- -D warnings"))
        $lintParts.Enqueue(@('clippy: for a trial on the mouse', "$clippy $ours $faults -- -D warnings"))
        $lintParts.Enqueue(@('clippy: the trial itself',
            "$clippy -p myelin-app --test trial --features dev-faults -- -D warnings"))
        $lintParts.Enqueue(@('clippy: the setup and the pictures',
            "$clippy -p myelin-app --test setup --test pictures --features recorded,dev-faults -- -D warnings"))
        # The tool of docs/ADD_YOUR_MOUSE.md, a workspace of its own; its tests never touch a mouse.
        $lintParts.Enqueue(@('probe: clippy', "$clippy --manifest-path $probe --all-targets -- -D warnings"))
        $lintParts.Enqueue(@('probe: tests', "cargo test --locked --manifest-path $probe --target-dir `"$lint`""))
    }
    $runs = New-Object Collections.Queue
    $windows = New-Object Collections.Queue
    $alone = New-Object Collections.Queue
    $building = $false

    if ($all -or $Only -eq 'format') {
        Start-Part 'format' 'format' "cargo fmt $ours --check"
        Start-Part 'probe: format' 'format' (
            "cargo fmt --manifest-path $probe --check -- --config-path `"$root\rustfmt.toml`"")
    }
    if ($all -or $Only -eq 'tests') {
        Start-Part 'build the tests' 'build' "cargo test --locked --no-run --message-format=json $ours $with"
        $building = $true
        if (-not $env:SIMPLE_STANDARD) {
            Write-Host '  NOT compared with the Simple apps: SIMPLE_STANDARD names no file' -ForegroundColor Yellow
        }
    }
    if ($all -or $Only -eq 'text') { Test-Text }

    while ($true) {
        $lanes = @($running | ForEach-Object { $_.Lane })
        if ($lintParts.Count -and $lanes -notcontains 'lint' -and ($two -or -not $building)) {
            $next = $lintParts.Dequeue()
            Start-Part $next[0] 'lint' $next[1]
            continue
        }
        $now = @($lanes | Where-Object { $_ -in 'run', 'windows' }).Count
        if ($windows.Count -and $now -lt $atOnce -and @($lanes | Where-Object { $_ -eq 'windows' }).Count -lt $withWindows) {
            $next = $windows.Dequeue()
            Start-Part $next.Name 'windows' "`"$($next.Program)`"" $next.Folder
            continue
        }
        if ($runs.Count -and $now -lt $atOnce) {
            $next = $runs.Dequeue()
            Start-Part $next.Name 'run' "`"$($next.Program)`"" $next.Folder
            continue
        }
        # What measures time runs when nothing else does.
        if ($running.Count -eq 0 -and $alone.Count) {
            $next = $alone.Dequeue()
            Start-Part $next.Name 'run' "`"$($next.Program)`"" $next.Folder
            continue
        }
        if ($running.Count -eq 0) { break }
        $ended = Wait-Part
        if ($ended.Lane -eq 'build') {
            $building = $false
            $programs = @(Get-TestPrograms $ended.File)
            Assert-NoneMissing $programs
            # The longest one mostly waits, so it begins first and the others go by beside it.
            foreach ($program in $programs | Sort-Object { $_.Name -ne 'app: care' }) {
                # The command line has all its tests outside.
                if ($program.Name -eq 'cli: inside') { continue }
                if ($program.Name -eq 'app: timing') { $alone.Enqueue($program) }
                elseif ($program.Name -like 'app: *' -and $program.Name -ne 'app: inside') { $windows.Enqueue($program) }
                else { $runs.Enqueue($program) }
            }
        }
    }

    $left = @(Get-ChildItem $temp)
    if ($left) {
        Write-Host "  LEFT BEHIND by the tests, and removed now: $($left.Count), such as" -ForegroundColor Yellow
        $left | Group-Object { $_.Name -replace '\d+' } | ForEach-Object { Write-Host "      $($_.Group[0].Name)" }
        Remove-Item -Recurse -Force $temp
    }

    Assert-TheirsAreAsBefore
    if ($all -and $commit -and $commit -eq (Get-Commit)) { [IO.File]::WriteAllText($passed, $commit) }
    if ($Hardware) {
        Start-Trial
        Assert-TheirsAreAsBefore
    }
    $done = $true
} finally {
    Stop-Parts
    $env:CARGO_BUILD_JOBS = $jobs
    $env:RUST_TEST_THREADS = $threads
}
if ($done) {
    $what = if ($Only) { "The part '$Only' passed" } else { 'All checks passed' }
    $count = if ($tests) { ", $tests tests" } else { '' }
    Write-Host "$what$count, in $(Get-Time $clock.Elapsed.TotalSeconds)." -ForegroundColor Green
}
