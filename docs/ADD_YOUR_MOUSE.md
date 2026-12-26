# Add your own mouse

Myelin Mouse knows one mouse so far, the Razer Basilisk V3 X HyperSpeed. This guide is for bringing it another one.
Most of the work is finding out what your mouse answers; what the app needs afterwards is usually one text file and
one drawing, no code.

It is written for someone comfortable with a command line. You do not need to know USB or Rust to get through steps 1
to 6.

## Contents

- [Before you start](#before-you-start)
- [What can go wrong, and how not to let it](#what-can-go-wrong-and-how-not-to-let-it)
- [Step 1: find the mouse](#step-1-find-the-mouse)
- [Step 2: take a snapshot](#step-2-take-a-snapshot)
- [Step 3: compare it with the known commands](#step-3-compare-it-with-the-known-commands)
- [Step 4: identify what is new](#step-4-identify-what-is-new)
- [Step 5: write the mouse file](#step-5-write-the-mouse-file)
- [Step 6: draw it, name its parts, try it](#step-6-draw-it-name-its-parts-try-it)
- [Step 7: a feature only your mouse has](#step-7-a-feature-only-your-mouse-has)
- [Bluetooth](#bluetooth)
- [What the app cannot do yet](#what-the-app-cannot-do-yet)
- [Mistakes others made, so you need not](#mistakes-others-made-so-you-need-not)
- [Sources](#sources)

## Before you start

You need Windows 10 or 11, the mouse on its receiver or cable, and [Rust](https://rustup.rs) with Microsoft's C++ build
tools. Get the source code with [git](https://git-scm.com), as the local check at the end asks git which files are there;
a downloaded archive is not enough. Then, in its folder, in PowerShell:

```powershell
cargo build --manifest-path tools/discovery/probe/Cargo.toml
function probe { cargo run -q --manifest-path tools/discovery/probe/Cargo.toml -- $args }
```

The first line builds `probe`, the tool this guide uses. The second gives it its short name, for as long as this
PowerShell window is open; stay in the folder of the source code.

**Close Razer Synapse and its background programs first**, every time. Synapse talks to the mouse through the same
channel: answers get mixed up, and it quietly writes its own settings back over yours.

A wireless mouse falls asleep while you read, and then answers nothing. Move it now and then.

## What can go wrong, and how not to let it

A setting you write stays in the mouse. Closing the program, restarting the computer or unplugging the mouse does not
undo it. So:

1. **Read before you write.** Reading is safe: a read your mouse does not know is answered "not supported" and changes
   nothing. A command whose id has its highest bit set (`80` to `FF`) is a read.
2. **Keep the first snapshot.** It is the only record of how your mouse was.
3. **Prove a write by writing back the value already there**, then reading it again. If the write means something
   other than you think, the mouse still ends with the value it had, or you see the difference at once.
4. **Never send device mode `03`** (class `00`, id `04`). It hands the buttons over to software, and on the verified
   mouse the DPI button stopped working. `probe` refuses to send it, and so does the app.
5. **Never try writes at random.** Among the ids nobody has identified there may be one that resets the mouse or
   starts a firmware update.

This is your own risk to take. Nobody can promise that a command which is harmless on one mouse is harmless on
another.

## Step 1: find the mouse

```powershell
probe list
```

Every Razer interface is listed with its product id. A mouse usually shows several; note the product id (four digits
such as `00B9`). In every command below, `00B9` stands for it: write your own. A mouse with a cable and a receiver
often has **a different product id for each**, and then needs a file for each. Then:

```powershell
probe find 00B9
```

This asks each interface for the firmware version, with each transaction id Razer's mice are known to use, and prints
the pair that answered. These two numbers are `control_interface` and `transaction_id` in the mouse file. Nothing
answered? Wake the mouse, check that Synapse is closed, and try again. A mouse that still does not answer may speak
another protocol, which is out of this guide's reach.

## Step 2: take a snapshot

```powershell
probe snapshot 00B9 first.txt
```

It asks every read in classes `00` to `0F`, ids `80` to `8F`, and what every button does, and writes down each one
that answers. This takes about half a minute and only reads. The serial number is left out, so the file can be shared.

**This file alone is a real contribution**, even if you stop here.

## Step 3: compare it with the known commands

[PROTOCOL.md](PROTOCOL.md) lists the commands verified so far. For each one that also answers on your mouse, check
that the bytes make sense, not only that there are some:

| Look at | It is right when |
|---|---|
| `04/85`, `04/86` (DPI, its stages) | the numbers are the DPI your mouse is set to |
| `00/85` (report rate) | the code matches the rate you know it has |
| `07/80` (battery) | the level agrees with what Synapse or the mouse's light said |
| `02/84`, `02/8C` (controls, their actions) | the count matches the buttons on the mouse. Each direction of the wheel counts as one |

A single read is `probe read 00B9 07/80 02`: class and id, then the data size, then any arguments, all in hexadecimal.
The sizes are in PROTOCOL.md's tables.

**Which button is which?** The control numbers are not in order (`60` is the top button on the verified mouse). Change
one button at a time in Synapse, close Synapse, take a snapshot and compare (step 4).

Then prove the writes, one at a time:

```powershell
probe same 00B9 07/03 02
probe same 00B9 07/03 02 --write
```

The first line only shows what would be sent. The second sends the value the mouse already holds, reads it back and
says whether anything changed. For commands with arguments, add the ones the read needs. For the brightness:
`probe same 00B9 0F/04 03 01 01`.

`same` leaves button mappings alone on purpose: the mouse reports them with a shorter length than they must be written
with (PROTOCOL.md, reading a mapping). The app writes them correctly once the mouse file is there (step 6).

## Step 4: identify what is new

Synapse already knows your mouse, which makes it the best source there is:

1. Close Synapse. `probe snapshot 00B9 before.txt`
2. Open Synapse, change **exactly one** setting, close Synapse and its background programs.
3. `probe snapshot 00B9 after.txt`
4. `probe diff before.txt after.txt`

The lines that differ belong to that setting. Two settings changed at once cannot be told apart; the battery level may
differ by itself. Do it twice with two different values, and see that the bytes follow.

No difference? The setting may be one the mouse reports only when asked with the right arguments, or
one Synapse carries out itself while it runs. Two more places to look:

- **Synapse's own log** of your mouse, in `%LOCALAPPDATA%\Razer\RazerAppEngine\User Data\Logs\`, named
  `products_<product id in decimal>_mw …`. `Loaded deviceData` holds everything Synapse believes about the mouse. A
  line with `unsupportedmapping` means a button that Synapse, not the mouse, acts on. Take it as a hint, not as proof:
  some of it is a template shared by all mice.
- **Recording the USB traffic** with USBPcap and Wireshark while you change the setting in Synapse shows the write
  itself. Look for 90 bytes of data; PROTOCOL.md explains them.

PROTOCOL.md also lists [commands that answer without anyone knowing what they
mean](PROTOCOL.md#answered-but-not-understood). Your mouse may be the one that explains them.

**Write down each finding** with the command, the bytes before and after, and how you know. "It answered" proves that
a command exists. Only the effect (the button pressed, the light seen, the pointer measured) proves what it does.

## Step 5: write the mouse file

Copy `devices/razer-basilisk-v3-x-hyperspeed.toml` under your mouse's name and change it. **Leave out every table your
mouse does not have or you did not verify**: a feature is on because its table is there, and the app shows no control
for one that is not. That goes for `[mouse.bluetooth]` too, with `"bluetooth"` in `connections`: the ids and the list in
it are those of the other mouse. It comes back when you have been through [Bluetooth](#bluetooth).

| Table | What it says | Commands it uses |
|---|---|---|
| `[mouse]` | Name, `vendor_id`, `product_id`, `control_interface`, `transaction_id` (step 1), `protocol = "razer-90"`, `connections` (`"receiver"` or `"cable"`), the drawing's file name | firmware, serial number, device mode (all reads) |
| `[sensitivity]` | `min`, `max`, `step` in DPI, how many `stages` (at most 5), `separate_axes` | `04/05`, `04/06` |
| `[report_rate]` | `values` in Hz, out of 125, 250, 500 and 1000. The code for 250 (`04`) is a guess from the others: prove it before you list it | `00/05` |
| `[buttons]` | `profile`, the `controls` (their numbers and names), the kinds of `actions` | `02/0C` |
| `[lighting]` | `zones` (each with its LED number), `effects`, whether there is a `brightness`. The effect must read back (`0F/82`): the app shows it, and backs it up before the first change | `0F/02`, `0F/04` |
| `[battery]` | Nothing more: the table alone turns it on | `07/80` |
| `[sleep]` | `min`, `max`, `step` in seconds | `07/03` |
| `[low_power]` | `min_level`, the lowest level offered, out of 255 | `07/01` |

- **Test limits at both ends.** The highest DPI on the box is a promise by Razer; what the mouse takes and gives back
  is a fact. A limit copied from another project is a guess.
- **Set `locked = true` on the left button.** Nobody should be able to take away the click they need to undo it.
- **Mark the wheel's directions** with `wheel = "up"` and `wheel = "down"`. Giving a direction another job stops it
  scrolling, and the app warns only when it knows.

## Step 6: draw it, name its parts, try it

**The drawing** is an SVG in `devices/`, 484 by 400 units, seen from above, your own work and not a picture from
Razer. It needs the element `id="body"` and one element for each control, whose `id` is the control's id in the mouse
file. Each control's element says where its label goes: `data-anchor-x` and `data-anchor-y` (where the line touches
the control), `data-label-y` (the label's top) and `data-side` (`left` or `right`). Leave about 150 units free on both
sides for the labels. The existing drawing is the example to follow.

The app draws it itself and knows only a small part of SVG, less than a drawing program writes:

- The shapes are `path` (with the commands `M L H V C Q Z`, large or small) and `rect` (with `rx`). No circles, no arcs,
  no styles, no `defs`, and every shape has an `id`.
- They may stand in one group, `g`, whose `transform` is a `translate` and nothing else. The labels' places are in the
  units of the whole drawing, not moved with the group.
- `viewBox` has its numbers separated by spaces. Colors are for looking at the file; the app uses its own.

**The names** stand in the mouse file, in English, and appear in the app as you write them:

| Key | Where | Example |
|---|---|---|
| `name` | Each control and each light | `"Thumb button, back"`, `"Wheel light"` |
| `inside` | The same: its name in the middle of a sentence | `"the back thumb button"`, `"the wheel light"` |
| `place` | A control whose name does not say where it is, a sentence with its full stop; leave it out for the others | `"Under your thumb, at the back."` |

No two may have the same name. The brightness of a light is named after it: "Wheel light brightness".

**Try it**, with Synapse closed, and Myelin Mouse too if you have it (*Quit* in the menu of its icon beside the clock):

```powershell
cargo test
cargo run -p myelin-cli -- read > before.txt
cargo run -p myelin-cli -- backup
cargo run -p myelin-cli -- restore "<the file backup named>" --all
cargo run -p myelin-cli -- read > after.txt
Compare-Object (Get-Content before.txt) (Get-Content after.txt)
```

`cargo test` finds mistakes in the file and the drawing before the mouse does. The rest reads every setting, saves
them, writes every one back as it was and reads them again: the last line shows what differs between the two, which
must be nothing but the battery. This is the first moment the app's own code writes to your mouse, and it writes only
what is already there. `cargo run -p myelin-cli -- help` explains each command.

Then run your own Myelin Mouse (`cargo run -p myelin-app`) and try every control: change it, see that the mouse does it,
undo it. Press every button you remap. It has the same settings as an installed one; if *Start with Windows* is on,
Windows starts your build from then on, until you open the installed one again.

Before you offer your work, run the local check. Leave out its `-Hardware` switch: that trial is written for the
verified mouse.

```powershell
powershell -ExecutionPolicy Bypass -File tools\check.ps1
```

**What to send:** the mouse file, the drawing, new verified commands for PROTOCOL.md, your snapshot, and
which of the controls you tried by hand. "Not tried" is a perfectly good thing to write; a guess that looks like a
fact is not.

## Step 7: a feature only your mouse has

This is the step that needs code, about a hundred lines of Rust: one new file in `crates/core/src/features/`, and two
lines in `mod.rs` beside it, its `pub mod` and its factory in the list `standard()`. Nothing else in the app changes.

The complete example is `crates/core/tests/modularity.rs`: a mouse nobody has, with a tilt wheel whose speed can be
set, added without touching the app. In a file inside the core, `crate::` takes the place of its `myelin_core::`. Give
your table a name of its own: `tilt_wheel_speed` is taken, as the tests show with it that an unknown table is refused.
A feature says which table it reads, which settings it has, how to read each one, and which bytes write it. It never
sends anything itself: the app reads the old value, backs it up, sends, reads back and offers Undo, the same way for
every feature.

The interface draws the setting by itself, under "Also on this mouse", from the kind the feature gives it:

| Kind | Drawn as |
|---|---|
| `Range` (a number between two limits) | a slider with a number box |
| `Choice` (one of a few numbers) | buttons side by side, or below each other when they are too many for that |
| `Level` (0–255) | a slider in percent |
| `Switch` | a box to tick |
| `Readout` | the value, to read only |

To see all of them before your feature is written, without your mouse or any other, start a build that has a recorded
mouse in it. It cannot reach a real one, and with a folder of its own it leaves your settings alone:

```powershell
$env:APPDATA = "$PWD\target\recorded"
cargo run -p myelin-app --features recorded -- --own-settings
```

The settings it shows are invented, and go by their ids. They are there to be looked at: the recorded mouse refuses to
change them. Close that PowerShell window afterwards, as its `APPDATA` now names the other folder.

The first part of the setting's id says on which screen: `power.wake_time` appears on Power, `lighting.…` on Lighting,
`buttons.…` on Buttons, `performance.…` or `sensitivity.…` on Performance, anything else on Device. Its name is part of
what the feature says of the setting: `Name::new("Tilt wheel speed", "the tilt wheel speed")`, alone and in the middle
of a sentence.

If your mouse has a known feature but lays out its bytes differently, that is also a new file, under a new table name.

## Bluetooth

Over Bluetooth the mouse refuses the commands above and has a second language of its own. It is described in
[PROTOCOL.md](PROTOCOL.md#the-bluetooth-channel), and `tools/discovery/gattprobe` speaks it. Do the receiver first:
you need its answers to recognize the same values here. Then write `[mouse.bluetooth]`: the ids your mouse has over
Bluetooth, `protocol = "razer-ble"`, and the `settings` you verified. Every setting not listed is shown as "only through
the receiver". What the app can say over Bluetooth stands in `crates/core/src/bluetooth.rs`: the commands of
PROTOCOL.md, for the first button profile and the light with LED number 1. A command beyond them needs a line there.
`gattprobe` looks for the ids of the verified mouse: put yours into `WANTED`, at its top.

## What the app cannot do yet

- **One light.** Lighting and Overview set the first zone in the mouse file. The brightness of another zone appears
  under "Also on this mouse"; its effect does not.
- **Report rates** other than 125, 250, 500 and 1000 Hz. The code for 250 is not verified on any mouse here.
- **More than five DPI stages.** The mouse file is refused with more: the known command has room for five.
- **The second set of button actions** (HyperShift), profiles stored in the mouse, and macros.
- **Another light than a wheel's, in pictures.** The texts call it what the mouse file calls it, but the small picture
  beside the effects is drawn as a wheel.

## Mistakes others made, so you need not

Each of these happened. [DISCOVERY.md](DISCOVERY.md#mistakes-made-and-their-lessons) has the long versions and more of
them.

- **Believing another project over the mouse.** Another driver's layout for the DPI stages was off by a byte on this
  mouse. Every number it gave looked like a DPI. The bytes on your screen win.
- **Calling something impossible because nobody had done it.** Remapping buttons was once written off that way. One
  round of harmless reads found the command.
- **Changing two things in one try.** Two unknown controls were tried with two different layouts; one stayed silent,
  and nobody could say why.
- **Trusting a result that always says yes.** A test for "which action changes the DPI" said yes seven times out of
  seven, because Synapse was still running and answering the button itself.
- **Taking a strange default for a useless one.** The wheel's directions are mapped to "mouse button 9" and "10",
  which Windows ignores. They looked free. They are how the mouse says "scroll".
- **Reading "no answer" as "not allowed".** Status `04` means the mouse is asleep, off or out of range. Move it.

## Sources

- [PROTOCOL.md](PROTOCOL.md) and [DISCOVERY.md](DISCOVERY.md) in this repository.
- [OpenRazer](https://github.com/openrazer/openrazer), the Linux driver: product ids, transaction ids and commands of
  hundreds of devices. A source of guesses to check, and a very good one.
- [OpenSnek](https://github.com/gh123man/OpenSnek): Razer's mice over Bluetooth.
- [USBPcap](https://desowin.org/usbpcap/) and [Wireshark](https://www.wireshark.org) for recording USB traffic.
- The USB-IF's [HID Usage Tables](https://usb.org/document-library/hid-usage-tables-17) for key and media codes.
