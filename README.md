# Myelin Mouse

<img src="design/icon/icon.svg" width="96" align="right" alt="">

A small, fast Windows program that sets up a Razer mouse without Razer Synapse, and writes your settings into the mouse itself. No
account, no service, no internet.

![Overview: the mouse, its battery, the sensitivity stages, the light and the changed buttons](docs/screenshot.png)

**It works with one mouse so far: the Razer Basilisk V3 X HyperSpeed**, through its receiver and over Bluetooth. Another Razer mouse
can be added with a text file and a drawing, mostly without code: [Add your own mouse](docs/ADD_YOUR_MOUSE.md).

- **Your settings live in the mouse.** They work while the program is closed, and on another computer.
- **Sensitivity.** One to five stages from 100 to 18000 DPI, with separate values for sideways and for up and down if you like, and
  the report rate.
- **Buttons.** Every button but the left one, and both directions of the wheel, can be a mouse button, a key or shortcut, a media
  key, or nothing.
- **Light and power.** Six effects, any color, the brightness; the sleep timer and the low power mode.
- **Nothing is lost.** Before the first change it saves how your mouse was. Every change is read back from the mouse and can be
  undone, and one command undoes them all.
- **Light on the computer.** One program without a browser inside. When you close its window it ends, unless you keep it in the
  tray: then its icon shows the battery or the active stage, and it can tell you when the battery gets low.
- **Light or dark**, as Windows is.

## Installing

Download `MyelinMouse-<version>-setup.exe` from the [latest release](../../releases/latest) and run it. It needs 64-bit Windows 10
or 11 and installs into *Program Files*, for everyone on the computer. Windows shows two warnings on the way:

- **"Windows protected your PC"**: it says so of every program that is new and not signed. A signature costs money every year, and
  this program is free. *More info > Run anyway* goes on. Do that only with a file from this page, or [build it
  yourself](#building).
- **"Do you want to allow this app from an unknown publisher to make changes to your device?"**: whoever writes into *Program Files*
  needs an administrator's consent, and the publisher is unknown for the same reason. Only the setup needs that consent; the program
  itself never asks for it.

Close Razer Synapse if you have it. Both programs would talk to the mouse at once, so Myelin Mouse sends nothing while Synapse runs.
[Leaving Synapse](docs/LEAVING_SYNAPSE.md) tells what changes without it, such as the DPI button behind the wheel.

- **To update**, run a newer setup. It replaces the installed program in place. When the program is open it is closed first, once a
  change to the mouse that has begun is finished, and comes back as it was.
- **To remove it**, use Windows' settings like for any other program. It asks whether your settings and the mouse's backups should
  go too. What the mouse is set to stays as it is.
- **Its font** goes into Windows as well, so your other programs can use it, and leaves with the program. One that was there before
  stays as it is.

## Keys

Every job has one key, and the keys are fixed.

| Key | What it does |
|---|---|
| `Tab` / `Shift+Tab` | The next or the previous control |
| `←` `→` `↑` `↓` | Move in a list, and move a slider by one step |
| `Space` / `Enter` | Press what has the keyboard, or choose it in a list |
| `F5` | Reads every setting from the mouse again |
| `Esc` | Takes back what is being typed, or closes an explanation or a question |
| `F1` | Opens and closes the list of features |

While an arrow key stays down, a slider only moves; the value is written to the mouse when the key comes up.

The *i* at the right end of the bar, or `F1`, opens the list of everything the program can do, with its keys. The menu behind
`...` has the commands, among them *Undo all changes*, and the switches for the tray. Rest the mouse on a button of the bar to see
its name and its key.

![The features](docs/features.png)

## The screens

| | |
|---|---|
| ![Performance: the sensitivity stages and the report rate](docs/performance.png) | ![Buttons: what each control does](docs/buttons.png) |
| ![Lighting: effect, color and brightness](docs/lighting.png) | ![Power: battery, sleep timer and low power mode](docs/power.png) |

- **A change is written as soon as you make it.** There is no button for saving. A message says what the mouse now holds, with
  *Undo* beside it. When a change fails it says why, and shows what the mouse holds instead.
- **The report rate can be changed only through the receiver.** Everything else also works over Bluetooth.
- **"Set by other software"** stands where Synapse has given a button something that Myelin Mouse does not know. It stays until you
  choose something else.
- **Device** has the mouse's serial number and firmware, which of Razer's drivers are in use, *Undo all changes*, and the last 200
  messages between the program and the mouse.

## In the tray

It starts off. *Keep Myelin Mouse in the tray* in the menu behind `...` leaves the program beside the clock when you close its
window. Then:

- the icon shows the mouse, its battery, the active stage, or two of them, and its menu opens the window or ends the program;
- a notification can tell you when the battery falls to a level you choose, and once more at 5%;
- the program can start with Windows, without opening its window.

Windows puts a new icon into the hidden ones (`^`). Drag it onto the taskbar to keep it in sight.

## What it remembers

The program has no settings window. What you choose in its menu, the level of the low battery notification, and the place of the
window are kept in `%APPDATA%\Myelin Mouse\settings.ini`, a small text file of your own that updates leave alone. When it cannot
be read, the program starts as if it were new and leaves the file as it is. Beside it are:

- `backups`: each time the program is about to make its first change, every setting as it was. The last 20 are kept for each mouse;
- `state.json`: the color you last used with each effect, because the mouse holds only one.

## Not there

- **Not yet**: profiles, the second set of buttons (HyperShift), macros, starting programs with a button, switching stages with the
  DPI button, lift-off distance and calibration. [The list of features](docs/FEATURES.md) says what is known of each.
- **Not planned**: updates of the mouse's firmware, a Razer account or cloud, light that follows a game, other makers' mice.
- **No settings, no other languages**: the keys, the font and the colors are fixed, and it speaks English.
- **It never looks for updates** and sends nothing anywhere.

## Building

You need Windows 10 or 11 (64-bit), [Rust](https://rustup.rs), and Visual Studio 2022 or its build tools with *Desktop development
with C++*.

```powershell
cargo run --release -p myelin-app
```

An installed Myelin Mouse that is open has to be closed first: only one can hold the mouse, so its window would come to the front
instead.

`installer\build.cmd` builds the program as it is given out, looks that nothing of your computer is in it, gathers the licences,
and makes the setup, `dist\MyelinMouse-<version>-setup.exe`. It needs [Inno Setup 7](https://jrsoftware.org/isdl.php).

The version number is at the top of `Cargo.toml`. After changing it, build the program once, and the two probes in `tools/discovery`
that use its core, `probe` and `btprobe`, so that their lock files name it too.

## How it works

- `crates/core` knows mice and their messages, and nothing of windows. Every write goes through one guard there: it saves a backup,
  reads the old value, writes, and reads back. `crates/cli` is a small command line on top of it.
- `devices` has one text file and one drawing for each mouse. They are built into the program.
- `crates/host` is the one thread that speaks with the mouse, the program's own settings, and what is asked of Windows.
- `crates/app` is the window, drawn with Windows' own functions alone, the screens, and the icon beside the clock.
- `installer/setup.iss` is the setup and the removal.

[ARCHITECTURE.md](docs/ARCHITECTURE.md) tells it whole. [PROTOCOL.md](docs/PROTOCOL.md) has the commands that the mouse understands,
[DISCOVERY.md](docs/DISCOVERY.md) how they were found.

### A Myelin Keyboard, or a Myelin Headset

Myelin Mouse sets up mice and nothing else. A program for another kind of device is meant to be one of its own that begins as a copy
of this one, not a part of it.

- **Common to all of them:** the message of 90 bytes and its checksum, the guard with its backups and its undo, features as
  modules that a device's file switches on, the thread that owns the device, the window with its controls, the tray, the setup and
  the tests.
- **A mouse's own:** `devices`, the modules for sensitivity, report rate and buttons in `crates/core/src/features`, the screens
  Overview, Performance and Buttons with the drawing, and what the icon beside the clock shows.
- **To change first:** every name by which Windows knows the program. They are the folder in `%APPDATA%`, the entry of *Start with
  Windows*, the id of the notifications, the classes of the windows, the program's file name, and `AppId` in `installer/setup.iss`.
  Two programs that share one of them would take each other's place.
- **Then the device:** find out what it answers, as [Add your own mouse](docs/ADD_YOUR_MOUSE.md) does. That a command works on this
  mouse says nothing about a keyboard.

## Tests

```powershell
powershell -ExecutionPolicy Bypass -File tools\check.ps1
```

It runs every test, looks through the code, and needs no mouse: the program that is tried has a recorded one in it. The windows
open on a desktop of their own that is never on screen, so you can go on working. [How the tests are
made](crates/app/tests/README.md).

What only the visible screen shows, such as whether Windows draws a menu, is tried with `tools\check.ps1 -Screen`. It takes the pointer
and the keyboard for a few minutes: start it and leave both alone.

`installer\test.ps1` installs, updates and removes a setup made for it, just as unseen. It needs Inno Setup.

## Thanks

To [OpenRazer](https://github.com/openrazer/openrazer), whose Linux driver was the starting point for the commands, and to
[OpenSnek](https://github.com/gh123man/OpenSnek), which found out how Razer's mice are set up over Bluetooth.

## Licence

Myelin Mouse is free software: you can redistribute it and/or modify it under the terms of the [GNU General Public
License](LICENSE), version 3 only, as published by the Free Software Foundation. It comes without any warranty: it writes into your
mouse's memory, and you use it at your own risk.

It comes with the font JetBrains Mono, which stays under the SIL Open Font License 1.1: anyone may pass it on with a program of any
licence, as long as it is not changed under its name, not sold alone, and its licence goes with it. The licences of the libraries in
the program are installed beside it, in `THIRD-PARTY-LICENSES.txt`.

Myelin Mouse is not made, supported or approved by Razer. Razer, Basilisk, HyperSpeed, HyperShift, Chroma and Synapse are
trademarks of Razer Inc., named here only to say what the program works with.
