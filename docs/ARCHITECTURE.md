# Architecture

How Myelin Mouse is built, derived from what the app does ([PRODUCT.md](PRODUCT.md)) and how it looks
([`design/`](../design/README.md)).

## Contents

- [The shape in one picture](#the-shape-in-one-picture)
- [1. Between the window and the mouse](#1-between-the-window-and-the-mouse)
- [2. Describing a mouse](#2-describing-a-mouse)
- [3. Feature modules](#3-feature-modules)
- [4. Proof of modularity](#4-proof-of-modularity)
- [5. Error model](#5-error-model)
- [6. Write safety](#6-write-safety)
- [7. Trying error states on the real mouse](#7-trying-error-states-on-the-real-mouse)
- [8. Process model](#8-process-model)
- [9. Living alongside Synapse](#9-living-alongside-synapse)
- [10. What keeps it fast and light](#10-what-keeps-it-fast-and-light)
- [11. Folder layout, tests, the local check and the release](#11-folder-layout-tests-the-local-check-and-the-release)
- [Facts checked on the mouse](#facts-checked-on-the-mouse)
- [Choices made, and what was set aside](#choices-made-and-what-was-set-aside)

## The shape in one picture

```
┌────────────── crates/app: MyelinMouse.exe, the window's thread ───────────────┐
│ screens     one file for each page: lays it out, says what a person wants     │
│ controls    sliders, lists, fields, the drawing: laid out, drawn, named       │
│ tray        the icon beside the clock, its menu                               │
│ model       what is known and asked for; every text about it                  │
│ frame       windows, bar, menu, Features, messages, keys, screen reader       │
└───────────────▲───────────────────────────────────────────┬───────────────────┘
                │ events, the snapshot                      │ requests
┌───────────────┴────────────── crates/host ────────────────▼───────────────────┐
│ the mouse worker (one thread): the only owner of the connection, a queue,     │
│ writes that wait together become one                                          │
│ the program's settings · what is remembered of the light · Windows itself     │
└────────────────────────────────────┬──────────────────────────────────────────┘
┌────────────────────────────────────▼─────────── crates/core ──────────────────┐
│ mouse descriptions (from devices/*.toml) · feature modules · write guard ·    │
│ backup · report format · transport: USB receiver (hidapi), Bluetooth          │
└────────────────────────────────────┬──────────────────────────────────────────┘
                                     ▼
                the mouse's control interface (HID feature reports)
```

- **`crates/core`** knows mice and bytes and nothing about windows or trays. It is the only code that builds a report,
  and the only code that can send one.
- **`crates/host`** is everything between the core and a window, with no window in it: the one connection to the mouse
  (through a worker thread), the program's own settings, and everything that is asked of Windows, behind one trait
  (`System`), so a test can neither see nor change what the person at the computer has.
- **`crates/app`** is the program. It draws its window itself with Windows' own functions (Win32 and GDI) and holds no
  knowledge of the protocol: it asks for settings by name and shows what the host tells it.
- **`crates/cli`** is a small command-line tool on top of the core, for people adding a mouse and for checking one by
  hand: read everything, back up, restore, show the exchange log. It goes through the same write guard as the program,
  and like it sends nothing while Synapse runs.
- **`devices/`** holds one description file per mouse, with the names of its parts, and its drawing.

## 1. Between the window and the mouse

The window's thread never waits for the mouse. It holds a `Worker`, whose functions only put a request into a queue, and
it is told what happened by events on another channel; a message to its hidden window wakes it for each. Both sides use
the same Rust types (`crates/host/src/contract.rs`), so they cannot drift.

### Requests

| `Worker` | What comes of it |
|---|---|
| `set(setting, value)` | A ticket; `Write` events with it tell how it goes. One that waits is replaced by a later one for the same setting |
| `undo(ticket)` | Writes back the value that the confirmed change `ticket` replaced. The last 50 are kept; for an older one, or one made to another mouse, comes `UndoForgotten` |
| `undo_all()` | Puts back the backup the core took before the first write since the program opened (kept across reconnections, for that mouse's serial number; one taken over Bluetooth gains what only the receiver reaches from a later backup): only the settings that differ, through the write guard. One `UndoAll` event tells the whole result |
| `undo_preview()` | At once: when that backup was taken, and each setting that differs now. Nothing before the first write |
| `refresh()` | Reads everything again, or looks for the mouse when there is none |
| `look_now()` | For when Windows tells that some device came or went: looks for the mouse, or reads from the one that is there, to notice that it is gone |
| `snapshot()` | At once: everything known now (below) |
| `diagnostics()`, `watch_diagnostics(open)`, `clear_diagnostics()` | The last 200 exchanges, across reconnections. While watched, new ones come as events |
| `window_open(open)` | Sets how often the worker looks at the mouse and for Synapse (section 8) |
| `finish(within)` | The only one that waits: until every change that was asked for is made, or the time is over |

### Events

| Event | Carries | Shown as |
|---|---|---|
| `Connection` | `Looking`, `Ready`, `NoMouse`, `Asleep`, `SynapseRunning`, `Lost` | The connection states of PRODUCT.md |
| `Mouse` | The mouse found and what it can do (`MouseInfo`): its connection, its settings with their kinds and limits, its drawing, and `unreachable`, the settings that connection does not reach | Everything that depends on the mouse; an unreachable setting is gray, "Only through the receiver" |
| `Value` | A setting and the value just read from the mouse | The control's value |
| `Write` | Ticket, setting, the value asked for, whether it is an Undo, and the phase: `Writing`, `Confirmed{before, after}`, `Sent{before}` (a setting the mouse cannot report; the verified mouse has none), `Failed{code, detail, value_now}` | The writing mark, the messages |
| `Battery` | Percent and when it was read | Bar, Overview, Power, tray |
| `Lighting` | What Myelin Mouse remembers of the light, by effect setting: the last effect other than off, the color last used with each, the reactive speed | Lighting, Overview's light switch |
| `UndoAll`, `UndoForgotten`, `Repaired` | What was put back, and each failure with its code | One message |
| `Diagnostics` | New exchanges, only while they are watched | The log on Device |

The host keeps a `Snapshot` of all of it up to date before it tells an event. The model (`crates/app/src/model`) is the
window's side of it. What stands in it comes from the mouse or from Windows, never from what was asked of them: a value
being written is kept apart until the mouse is read again.

### Settings, one per control

Values cross in the units the screens show (DPI, Hz, seconds); conversion to the mouse's units (report-rate codes,
big-endian bytes) happens in the core, in one place per feature. One kind of value is the exception: a level the mouse
keeps as 0–255 (brightness, the low power threshold, the battery) crosses as that level, so a value read from the mouse
can always be written back exactly, even one no percentage maps to. The core's `percent_of` and `level_of` turn it into
the percentage the screens show and back.

| Setting id | Value | Screens (PRODUCT.md) |
|---|---|---|
| `sensitivity.stages` | `{ stages: [{x, y}], active }`; one value per stage unless axes are separate | Performance, Overview, tray icon |
| `sensitivity.current` | `{x, y}`; read only in the window; written by the core together with the active stage, and put back by a restore | Performance and Overview (the notice that the sensitivity is not one of the stages) |
| `report_rate` | `125 \| 500 \| 1000` (the values the mouse file lists) | Performance |
| `buttons.<control>` | `Action`: `Mouse(1–5)`, `Key{modifiers, key}`, `Media(code)`, `Nothing`, `Scroll`, `HyperShift`, `Unknown(raw bytes)`. Its `SettingKind::Action` carries the control, the kinds of action offered and the media codes | Buttons, Overview |
| `lighting.<zone>.effect` | `Off`, `Static{colour}`, `Breathing{colour}`, `Spectrum`, `Wave`, `Reactive{colour, speed}`, or `Unknown{raw}`: an effect the program does not offer, kept byte for byte, shown as "Set by other software" and only ever put back. `lighting.wheel.effect` on this mouse | Lighting, Overview's light switch |
| `lighting.<zone>.brightness` | A level 0–255, shown as 0–100% | Lighting |
| `power.sleep` | Seconds, 60–900 | Power |
| `power.low_power` | A level 0–255, from the mouse file's `min_level` (1) up; shown as a percentage | Power |
| `battery` | A level 0–255, read only; the `Battery` event carries it as a percentage | Bar, Overview, Power, tray |
| `identity` | Serial number, firmware version, device mode; read only. The name, the ids and the connection are in `MouseInfo` | Device |

The program's own settings are few, and none of them is written to the mouse: `keep_in_tray`, `start_with_windows`,
`low_battery`, `low_battery_at`, `tray_icon`, and the last place of the window (section 8).

### What a mouse can do

`MouseInfo.settings` lists what this mouse has, read from its description: each setting with its name, its kind and its
limits. A screen shows a control only when its setting is there, so a mouse without lighting simply has no Lighting in
the list of screens, without a line of the window's code changing. Overview, Performance (it also has Windows' own
pointer setting) and Device are always there. Lighting and Overview show the first light; the brightness of any other
appears under "Also on this mouse".

A setting that only one mouse has (see [3](#3-feature-modules)) is of a general kind (`Range`, `Choice`, `Level`,
`Switch`, `Readout`) with its unit and limits. The window lays it out in a section "Also on this mouse"
(`crates/app/src/screens/also.rs`). The first part of its id says on which screen (`power.wake_time` on Power; a name no
screen owns, on Device), and its name comes with it.

## 2. Describing a mouse

**Target met: a new mouse is one data file, plus a drawing, for every feature this mouse shares with others.** Code is
needed only for a feature no existing module covers, or for a feature whose bytes are laid out differently.

`devices/razer-basilisk-v3-x-hyperspeed.toml`, sketched:

```toml
[mouse]
name = "Razer Basilisk V3 X HyperSpeed"
vendor_id = 0x1532
product_id = 0x00B9
control_interface = 0          # the HID interface that carries feature reports
transaction_id = 0x1F
protocol = "razer-90"          # the 90-byte report with an XOR checksum
connections = ["receiver", "bluetooth"]
drawing = "razer-basilisk-v3-x-hyperspeed.svg"

[mouse.bluetooth]              # its Bluetooth channel: how it shows there, and what that channel reaches
vendor_id = 0x068E
product_id = 0x00BA
protocol = "razer-ble"
settings = [
  "identity", "battery", "power.sleep", "power.low_power",
  "sensitivity.stages", "sensitivity.current",
  "buttons.left", "buttons.right", "buttons.wheel_click", "buttons.thumb_back", "buttons.thumb_front",
  "buttons.wheel_up", "buttons.wheel_down", "buttons.hypershift", "buttons.top",
  "lighting.wheel.effect", "lighting.wheel.brightness",
]                              # everything but the report rate

[sensitivity]
min = 100
max = 18000
step = 50
stages = 5
separate_axes = true

[report_rate]
values = [125, 500, 1000]

[buttons]
profile = 1
actions = ["mouse", "key", "media", "nothing", "hypershift"]

[[buttons.controls]]           # one for each control, nine on this mouse
id = "left"
code = 0x01
name = "Left button"           # alone, or at the beginning of a sentence
inside = "the left button"     # in the middle of one
locked = true

[[buttons.controls]]
id = "wheel_up"
code = 0x09
name = "Wheel up"
inside = "wheel up"
place = "Rolling the wheel away from you."
wheel = "up"

[lighting]
zones = [{ id = "wheel", led = 0x01, name = "Wheel light", inside = "the wheel light" }]
effects = ["off", "static", "breathing", "spectrum", "wave", "reactive"]
brightness = true

[battery]                      # nothing more: the table alone turns it on

[sleep]
min = 60
max = 900
step = 30

[low_power]
min_level = 1                  # the mouse accepts 0, which would never trigger (PROTOCOL.md)
```

- **Found without code.** A build script in `crates/core` embeds every file in `devices/`, the drawings with them.
  Finding a mouse walks the attached HID devices and matches vendor id, product id and interface against the embedded
  list, so the search code never names a mouse. When no receiver answers, a mouse whose file has `[mouse.bluetooth]`
  is looked for over Bluetooth by those ids.
- **Over Bluetooth** (`crates/core/src/bluetooth.rs`, `bluetooth/windows.rs`). The mouse's Bluetooth channel is Razer's
  own Bluetooth LE service, reached through Windows' Bluetooth LE API (PROTOCOL.md, the Bluetooth channel). It is a
  second transport under the same link: it takes the receiver's 90-byte requests, translates each command verified on
  that channel into its 4-byte key and payload, and gives the answer back laid out as the receiver's, so features,
  retries, the log and the write guard are the same on both. A command with no verified translation answers "not
  supported" and nothing is sent; the device mode write has none, and the transport refuses its key too. A stages write
  reads the stages first, because that channel's write carries every stage slot. The settings a connection reaches are
  the file's `settings` list; the session refuses the others (`Forbidden`), leaves them out of reads and backups, and
  names them to the window. Diagnostics shows the receiver's commands on both. For about 10 seconds after a program lets
  the service go, Windows opens it as nothing: the core asks again for a second, the program finds it at its next look,
  and the command-line tool waits up to 20 seconds. A mouse that falls asleep on Bluetooth while it is still storing a
  write loses a group of its settings (PROTOCOL.md): when the worker finds it again after losing it, it compares what it
  reads with what the mouse held before, writes back every restorable setting that differs (the active stage and the
  current DPI excepted, which the DPI button changes), and tells it (`Repaired`), which the window shows as a message.
- **Validated by tests.** `cargo test` parses every file with the core's own parser and builds its features with the
  standard registry: every table known, every setting id and every name unique, every control present in the drawing,
  and everything in the drawing understood by the program.
  A broken file fails the local check with the file and the reason, before it can ship. The build script only embeds, so
  the reason comes from the one parser the app itself uses rather than a second copy of it.
- **The drawing** is Myelin Mouse's own SVG, one per mouse, used by Buttons and Overview. Each control's shape has the
  control id as its element id; its callout is placed by attributes on the same element, in the drawing's own units:
  `data-anchor-x` and `data-anchor-y` (where the leader line touches the control), `data-label-y` (the top of the
  label) and `data-side` (`left` or `right`). The program reads the file itself (`crates/app/src/controls/drawing.rs`)
  and knows only what such a drawing needs: `path` and `rect`, in a group that may move them
  ([ADD_YOUR_MOUSE.md](ADD_YOUR_MOUSE.md), step 6).
- **The names** of a mouse's parts stand in its file, in English, as the program shows them: `name` alone or at the
  beginning of a sentence, `inside` in the middle of one, `place` for a control whose name does not say where it is.
  What every other setting is called is said by its feature (`SettingSpec::name`). So a new mouse needs no text anywhere
  else.
- **`connections`** names how the mouse connects: `receiver` or `cable` for the USB channel, which the window shows,
  and `bluetooth`. A mouse with a different product id on its cable than on its receiver has a file for each.
- **Section names follow features, not files.** A table such as `[sensitivity]` turns the sensitivity feature on for
  this mouse and gives its limits. A mouse that lays out the bytes of a feature differently needs a feature module of
  its own, under a table name of its own, which is code (next section). No mouse has needed one yet.

## 3. Feature modules

A feature module is one Rust file under `crates/core/src/features/` that knows one feature for one protocol: which
commands it uses, how to encode a value and decode an answer, how to validate against the mouse's limits, and which
settings it exposes.

```rust
pub trait Feature: Send + Sync {
    /// The table name in a mouse file.
    fn name(&self) -> &'static str;
    /// Settings this feature adds, with their capability descriptions, for this mouse. Each says whether the mouse
    /// can report it, whether a person may change it, and whether a restore puts it back.
    fn settings(&self) -> Vec<SettingSpec>;
    /// Reads a setting from the mouse.
    fn read(&self, link: &mut dyn Exchange, setting: &str) -> Result<Value>;
    /// The exchanges that change `setting` from `before` (what the mouse holds now, if it can be read) to `value`,
    /// built but not sent: the write guard sends them.
    /// Refuses a value the window does not offer.
    fn plan_write(&self, setting: &str, before: Option<&Value>, value: &Value) -> Result<WritePlan>;
    /// The exchanges that put back a value the mouse held before, offered or not. `plan_write` unless overridden.
    fn plan_put_back(&self, setting: &str, before: Option<&Value>, value: &Value) -> Result<WritePlan>;
    /// Every write command this feature may plan. The guard sends nothing else.
    fn writes(&self) -> Vec<Command>;
}

pub trait FeatureFactory: Send + Sync {
    /// The table name in a mouse file, such as "sensitivity".
    fn key(&self) -> &'static str;
    /// Builds the feature from that table, or says what is wrong with it.
    fn build(&self, table: &toml::Value, mouse: &Header) -> Result<Box<dyn Feature>>;
}
```

- **Plugged in through a registry.** `Registry::standard()` holds the factories for the shared features (sensitivity,
  report rate, buttons, lighting, battery, sleep, low power). A mouse file's tables are matched to factories by name; an
  unknown table fails validation and names the file. Identity needs no table: every mouse has it.
- **A feature only one mouse has** is a new file and two lines in `crates/core/src/features/mod.rs`: its `pub mod`, and
  its factory in the list `standard()`. It touches no other feature, no host code and no code of the window: its
  settings are of general kinds, with their names, and the window lays them out (section 1).
- **A feature never sends.** It returns a `WritePlan` (the exchanges, and any other setting they move, with the value
  it should then hold); only the write guard sends (section 6). So no feature, standard or contributed, can skip the
  safety rules.
- **Whatever a feature reads, it can put back.** Other software may have left a value the window does not offer (a
  longer sleep time, another media key). `plan_write` refuses to choose it; `plan_put_back`, used by Undo, a restore
  and a repair, writes it back. A feature whose `plan_write` refuses values the mouse can hold overrides it.
- **Commands are data inside the module,** checked against the verified table, [PROTOCOL.md](PROTOCOL.md). A test
  per module compares its encoded bytes to the bytes in that table.

## 4. Proof of modularity

`crates/core/tests/modularity.rs`, kept green:

- An invented mouse, `crates/core/tests/devices/imaginary-mouse.toml`, with its own drawing and a feature no real
  module has (`tilt_wheel_speed`, a `range` from 1 to 10).
- The invented feature's module lives in the test, outside the core's source, and is added to the registry by the
  test: `Registry::standard().with(TiltWheelSpeed)`.
- The test loads the mouse, lists its settings (the invented one among them, with its general kind), reads and
  writes it through the write guard against a scripted transport, and checks the backup includes it and a restore puts
  it back. It also checks that the standard build refuses the file, naming it, and that adding the feature changes
  nothing for any shipped mouse.
- **It must pass without any change to existing files.** The check is mechanical: the test may only add files under
  `crates/core/tests/`. Writing it found the one change it needed: `Error::out_of_range` was private to the
  core, so a feature outside it could not report a value outside its limits. It is public now; nothing else changed.

The scripted transport is a test tool that answers exchanges from a script. It is never part of the program.

## 5. Error model

One error type in the core (`crates/core/src/error.rs`). Every error has a `Code` and its technical detail, which the
command line shows and the window does not. What a person is told stands in one place,
`crates/app/src/model/words.rs`, as PRODUCT.md has it under "Messages". Diagnostics has the exchanges themselves.

| Code | When | The user is told | Try again |
|---|---|---|---|
| `NoMouse` | No attached device matches a mouse file | No supported mouse found | By itself, when Windows tells of a new device (section 8) |
| `Asleep` | The receiver answers with status `0x04` | The mouse isn't answering; move it | By itself |
| `Lost` | `Asleep` or an I/O error after the mouse had answered | The mouse stopped answering | By itself |
| `Synapse` | A Synapse process is running | Razer Synapse is running | By itself, once Synapse is gone |
| `OpenFailed` | The interface exists but cannot be opened (access denied, held by another program) | No supported mouse found; while the mouse is still looked for, or lost, those words stay | By itself |
| `Refused` | Status `0x05` (not supported) or `0x03` (failed) after retries | Couldn't change {setting}. The mouse refused {value} | Yes |
| `Busy` | Status `0x01` (busy) to the end: a read that never got its value, or a stages write whose current DPI, written with it, was not kept | Couldn't change {setting}. The mouse was busy and took only part of the change; as `Refused` when the mouse does not hold {value} | Yes |
| `ReadbackDiffers` | The value read after a write is not the value written | The mouse holds {actual} instead of {wanted} | No: it would come out the same |
| `Io` | The feature report could not be sent or read | Couldn't change {setting}; the mouse stopped answering | Yes |
| `BackupFailed` | The mouse answered, but did not tell a setting for the session backup, or the backup could not be written to disk | Couldn't save a backup, so nothing was changed | Yes |
| `OutOfRange` | A value outside the mouse's limits reached the core | (a bug: the window prevents it) The mouse doesn't take {value} | No |
| `Forbidden` | A write the guard does not allow (section 6) | (a bug) Something went wrong; details in Diagnostics | No |
| `Internal` | Anything else | Something went wrong; details in Diagnostics | No |

Retry inside one exchange follows what earlier probing found on the wire: up to 5 attempts 10 ms apart for a reply that
belongs to another command (a leftover), an I/O hiccup, or a failed status; never for `0x04` (a sleeping mouse
answers the same five times) or for not supported. A read answered busy carries no value, and is asked again every
50 ms, up to 20 times. A write answered busy is read back as every write is; if the value read differs, the same
write is sent again after 150 ms, four sends in all (PROTOCOL.md, status codes). So is a stages write whose current
DPI, written with it, was not kept, and a write that cannot be read back, for as long as it is
answered busy. When the current DPI is not kept after the fourth send either, the write has failed (`Busy`), although
the mouse holds the stages.

## 6. Write safety

All of it lives in the core's **write guard**, the one path by which a write reaches the mouse. The command line and the
program use the same guard.

1. **Only declared writes.** A write is sent only if a feature module of the loaded mouse planned it. Anything else is
   refused with `Forbidden` before a byte is sent.
2. **Forbidden outright, in code.** Setting the device mode (`0x00/0x04`) is never planned by any module, and the guard
   refuses it with any argument, `0x03` above all, whatever asks. A test sends it through the guard and expects
   `Forbidden` and nothing on the transport.
3. **A backup before the first write of a session.** Every setting that can be put back and that the connection reaches
   (over Bluetooth, fewer than through the receiver) is read and saved to `backups/<serial>/<date-time>.json` (section
   8) before the first write to that mouse since the program started. A reconnect of the same mouse keeps the session's
   backup, so "Undo all" still goes back to how the mouse was before the program first changed it. If the mouse does
   not tell one of these settings, or the file cannot be saved, the write does not happen (`BackupFailed`): nothing is
   changed that could not be put back, and Undo all never leaves one out in silence. If the mouse stops answering
   during the backup, the write does not happen either, and is told as that (`Asleep`, `Io`), as at any other moment of
   a write. The next change tries the backup again. The core's session, which a reconnect starts anew, also takes a
   backup before its own first write; the worker keeps the first one, for each mouse's serial, and that is the one
   "Undo all" puts back.
4. **Read before write.** The setting is read fresh from the mouse just before writing, never taken from what the
   screen shows. That value is the change's "before", used by Undo.
5. **Validate.** The value is checked against the mouse file's limits (the low power threshold cannot be 0, the sleep
   timer stays in 60–900 s), whatever the window asked for. A value the mouse held before is put back without those
   limits (section 3); a locked control, 0 DPI and a malformed value are refused even then.
6. **Write, then read back.** A readable setting is confirmed only when the value read back equals the value written;
   otherwise `ReadbackDiffers`, with the value that the mouse really holds. After a busy answer, another setting that
   the plan moved is looked at too, and `Busy` says that it was not kept.
7. **One at a time.** The mouse worker owns the only connection and handles one request at a time. Requests for the
   same setting that arrive while one is in flight are merged: only the last is written (PRODUCT.md, writing a
   setting).
8. **Unreadable settings** are written and reported as `Sent`. No setting of the verified mouse is one; the path is
   there for a feature of another mouse.
9. **Undo** puts the change's "before" value back through the same steps. **Undo all** puts back the session backup,
   one setting at a time, and reports each. Over Bluetooth, a setting only the receiver reaches is reported as not put
   back if Myelin Mouse changed it, and left out otherwise.

The backup and restore were built and proven before anything else wrote: restore is tried by writing back the values
already on the mouse, and everything is read before and after to show nothing changed.

## 7. Trying error states on the real mouse

- **Produced for real:** no mouse (unplug the receiver), asleep (leave the mouse until it sleeps), lost (switch it off
  while the window is open), Synapse running (start Synapse).
- **A failed write** cannot be produced safely, so development builds have a fault switch: "make the next write fail",
  as `unreachable` or as `refused`. The write fails inside the guard **before anything is sent**, after the backup and
  the read-before-write, so the whole way of a failure (message, value read back, *Try again*) runs for real. A test
  asks for it through the pipe of `crates/host/src/steer.rs`, a person in the section *Development* on Device, and the
  command line has `--fail-next-write unreachable|refused` with `restore`, its only write. Tried on the real mouse: the
  failing setting's backup and read happened, its write was never sent, and the rest were restored.
- **Everything else is tried on the recorded mouse** (section 11), which can be told to fall asleep, refuse a command or
  lose settings.
- **Release builds contain none of it.** The switch is compiled only with the feature `dev-faults`, the recorded mouse
  only with `recorded`. `tools/release.ps1` fails if the program holds a mark of either (section 11).

## 8. Process model

**One process, one instance for each data folder.** A second start opens the window of the first, or brings it forward;
a second start at sign-in (`--tray`) changes nothing. Two instances would hold two connections to the same mouse and
interleave on the wire. The lock is a mutex whose name ends in a hash of the data folder, so a test with a folder of its
own never meets the program somebody uses.

**Two threads.**

| Thread | Does | Wakes |
|---|---|---|
| The window's | Windows, controls, menu, tray, the model | On a message: input, news from the worker, what Windows tells |
| The mouse worker | Owns the connection; runs reads, writes, backups in order; looks for Synapse; keeps the last 200 exchanges for Diagnostics | On a request, and by the table below (`crates/host/src/beats.rs`) |

A notification is handed to Windows from a short thread of its own, as its service may be slow to answer.

| The worker | Window open | Only the tray |
|---|---|---|
| Looks for a mouse that sleeps, cannot be opened, or that Synapse has | Every 2 s | Every 10 s |
| Looks for a mouse that is not there | When Windows tells of a device, for 10 s after it | The same |
| Looks for Synapse while the mouse answers | Every 5 s | Every minute |
| Reads the battery, the stages and the current DPI, which the mouse's own button can change | Every minute | Every 5 minutes |

Synapse is looked for right before every look for the mouse, every write and every battery read as well. A full battery
read within 10 s of a connection is read again a second later instead of shown: the mouse reports full until it has
measured it (PROTOCOL.md). While the tray is off and the window closed, nothing runs, because the program has ended.

**After a write**, the worker reads again the settings of the same feature that a person never writes themselves
(readable, not writable: `sensitivity.current` after `sensitivity.stages`), before it reports the write, so the window
sees a write and what it moved together. The feature is the part of a setting's id before its first dot.

**The windows.** A hidden window lives as long as the program: the worker wakes it, Windows tells it about devices,
themes and the end of the session, the icon beside the clock belongs to it, and the setup and a second start find it by
its class, `MyelinMouseHidden`. The window that is seen is made when it is needed and destroyed when it is closed. It
comes with its first picture already in it, at its last place unless its title bar would no longer be on a monitor.
Closing it ends the program while the tray is off; while it is on, only *Quit* in the menu of the icon ends it.

**What an input does.** Windows can send a message in the middle of almost every call. So the state of the window
(`crates/app/src/frame/state.rs`) is held only while it is changed or read. It calls nothing of Windows that could send
a message back: what has to be done there is noted and done afterwards, and an input that comes meanwhile waits its
turn. A page is laid out anew whenever something changed, from nodes (`controls/node.rs`) that carry place, look and
name together. The picture, the pointer, the keyboard and the screen reader (UI Automation, `frame/speak.rs`) all read
the same nodes, so nothing can be drawn without a name.

**Ending.** A change of the mouse that was asked for is finished first: for up to 10 s when a person ends the program or
a setup replaces it, for up to 2 s when Windows ends the session.

**Background features (K9).** All start off.

| Tray | Low battery notification | Start with Windows | Closing the window |
|---|---|---|---|
| Off | Off (needs the tray) | Off (needs the tray) | Ends the program |
| On | Optional | Optional | Leaves it in the tray |

- **Start with Windows** writes the value `Myelin Mouse` under `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`
  (`"<the program>" --tray`) and removes it when switched off. On every start the entry is made to match the setting. No
  service, no administrator rights.
- **The low battery notification** is Windows' own. It comes once when the battery reaches the chosen level (10–50%,
  15% by default), once more at 5%, and again only after the battery has been above the level. So that Windows shows the
  program's name on it, it is written under `HKCU\Software\Classes\AppUserModelId\Myelin.Mouse`, and removed when the
  tray is switched off.
- **The tray icon** is drawn by the program at a real pixel size (`crates/host/src/tray_draw.rs`), by the rules of
  `design/system/tray-icon.js`. It follows the scale of the display, the taskbar's theme and the high contrast mode when
  Windows tells of them; nothing looks again and again.
- **The tray menu** says the battery, or why the mouse is not reached, opens the window and ends the program. It changes
  nothing on the mouse.

**Where things are stored**, all in `%APPDATA%\Myelin Mouse`:

| File | Holds |
|---|---|
| `settings.ini` | The program's own settings and the last place of the window: lines `name = value`, with words for choices. A value that makes no sense is the default, and what the program does not know stays in the file. One that cannot be read is never written over. A change that cannot be saved is not made |
| `state.json` | Per mouse serial number: what is remembered of the light. A file that makes no sense is set aside as `state.broken.json` |
| `backups\<serial>\<date-time>.json` | Session backups; the newest 20 per mouse are kept |

Every file is written beside the old one and moved over it, so it is whole at every moment. Nothing goes to the
network: no update check, no telemetry, and the program does not even load the libraries for it.

## 9. Living alongside Synapse

- **What is checked.** The running processes, by executable name, against a list in the host: `RazerAppEngine.exe`
  (Synapse 4, installed in `C:\Program Files\Razer\RazerAppEngine\`), plus the names earlier Synapse versions are known
  by, each marked unverified until seen. Taking the process list is quick, so it is done right before every look for the
  mouse, every write and every battery read, and on the worker's beat (section 8). The command line looks once, before
  it looks for the mouse.
- **What happens while it runs.** The `SynapseRunning` state replaces the content (PRODUCT.md); the worker closes its
  connection and sends nothing. The tray icon shows that the mouse is not reached, and its tooltip says why. When
  Synapse is gone, everything is read again.
- **What the program does not do.** It never closes, blocks or changes Synapse or Razer's services, and it does
  not compare itself with Synapse (PRODUCT.md, D7).
- **How it is tried.** Starting Synapse to try its state could let Synapse write its own profile to the mouse, so no
  test starts it. A build with the recorded mouse is told that it runs, and the tests see the state replace the screens,
  a write refused with that reason and nothing sent, the tray's tooltip say so, and everything go on once it is gone.
  That the real Synapse is seen (fact 12) was tried by a person, with Synapse started by hand.
- **What is not known yet.** Where Synapse is installed, Razer's background services run with Synapse closed
  (`RzDeviceManager`, the Chroma SDK services, `RazerExperienceService` and others), as do the two drivers `RzCommon`
  and `RzDev_00b9`. Myelin Mouse works while they run, and no exchange of theirs was seen (fact 11 below), but whether
  any of them sends to the mouse on its own (a Chroma effect from a game, for example) is not known. The retry on a
  reply that belongs to another command absorbs a stray exchange.

## 10. What keeps it fast and light

- **The window comes with its first picture.** It does not wait for the mouse: the worker looks for the mouse beside it,
  and the screens fill when it has answered.
- **What the start does not need is loaded when it is first used.** Windows' own controls, its themes and UI Automation
  are linked late (`crates/app/build.rs`). The icon's pictures up to 64 pixels are not compressed, because unpacking
  them would cost the start time.
- **The font is Windows' own when the setup put it there.** Windows then keeps its drawn letters from one start to the
  next. Otherwise it is read from the folder `fonts` beside the program.
- **Nothing runs while nothing happens.** There is no animation, and the window never looks for news by itself. A timer
  runs only until something in the window has to change, such as a message that goes. The worker sleeps between its
  beats, which are slower while only the tray is there.
- **Smooth shapes without a library.** GDI has none, and waking a library for them would cost the start more than
  drawing them (`frame/curves.rs`).

`tools\check.ps1 -Compare <old.exe>` starts an older build and this one in turn and tells whether this one starts slower
or takes more memory. A number measured on one computer says nothing on another, so none stands here.

## 11. Folder layout, tests, the local check and the release

```
Cargo.toml              the Rust workspace, and the version, in one place
crates/
  core/                 myelin-core: report, transport, mouse descriptions, features, write guard, backup, errors,
                        the Bluetooth channel (bluetooth.rs, bluetooth/windows.rs)
    build.rs            embeds devices/*.toml and devices/*.svg
    tests/              modularity proof (with its invented mouse in tests/devices/), guard tests
  host/                 myelin-host: the worker and its beats, requests and events, settings, what is remembered,
                        the drawing of the tray icon, Windows (system/), and for tests the recorded mouse
                        (recorded/) and its steering (steer.rs)
  cli/                  myelin-cli, the command myelin-mouse: read, settings, backup, restore, log
  app/                  myelin-app: MyelinMouse.exe
    src/                frame, controls, model, screens, tray
    fonts/              JetBrains Mono NL and its licence
    tests/              the window, tried as a person uses it (tests/README.md)
devices/                one .toml and one .svg per mouse
design/                 the design system, and the icon
docs/
installer/              the setup and its script
tools/                  check.ps1, release.ps1, licences.ps1, pictures.ps1 (those of the README), razer-drivers.ps1,
                        discovery/ (the probes of DISCOVERY.md)
```

**Tests.**

| Level | What | How |
|---|---|---|
| Report | Building a request, the checksum, reading statuses | Pure functions, byte fixtures |
| Features | Every encoder and decoder against the verified bytes; validation at the limits | Byte fixtures from PROTOCOL.md |
| Write guard | Forbidden writes refused; backup before the first write; read before write; read back; one at a time | Scripted transport |
| Mouse files | Every file parses and validates; no two settings have one name; the drawing has every control, and nothing the program does not understand | Tests in the core, and in the program for the drawing |
| Modularity | The invented mouse with its invented feature | Section 4 |
| Host | The worker with the recorded mouse, its beats over hours in no time, the files | Tests in the host |
| The command line | Every command and wrong input, as a process of its own on the recorded mouse | `crates/cli/tests/commands.rs` |
| The window | Every screen, the menu, the tray, messages, keys, a screen reader, colors and scales | The built program with the recorded mouse, on a desktop that nobody sees, driven by messages (`crates/app/tests/README.md`) |
| On the visible screen | What Windows draws or does only there: every control of every screen, menus and those in them, presses on title, cross, edge and scroll bar, who is in front, the icon in the taskbar; every screen looked at in both themes | `tools\check.ps1 -Screen`, with the recorded mouse and the real pointer (`crates/app/tests/seen.rs`) |
| The setup | First installation, update while a change is being written, removal, the font that comes and goes with it, and that Windows then knows what it knew before | `installer\test.ps1`, with a setup that has other names than the real one |
| On the mouse | What only a real mouse can show, on whichever connection it is on: that it takes and gives back every kind of value the program writes, up to the ends of each. The sensitivity stages at 100 and 18000 DPI, off the slider's steps and with two values, another active one, one more and one less; every report rate (over Bluetooth it is gray); every control but the left button, with every kind of action; the six effects, the four speeds, colors and the brightness; the sleep timer and the low power mode. Then *Undo all changes*, and everything compared with the beginning. With somebody beside the mouse also that it falls asleep and wakes | `tools\check.ps1 -Hardware`, only with the mouse attached and Synapse closed; the steps in `crates/app/tests/common/trial.rs`, the care around them in `common/care.rs` |

**The recorded mouse** (`crates/host/src/recorded`) is a small one in memory, below the core's transport. It is given
the same reports as the real one and answers with the bytes of PROTOCOL.md, so the session, the write guard, the retries
and the worker above it are the real ones. A build has either this mouse or the real one, never both: one with the
feature `recorded` cannot reach a real mouse or the person's own Windows. It answers at once; a test can give it the
times of a real one, and the trial on the mouse is rehearsed with them on both connections.

**The local check**, `tools/check.ps1`, run before every commit. No cloud CI and no GitHub Actions: nothing here
spends money. It needs Rust and git.

Its parts run in lanes beside each other, and the first that fails ends the others:

1. The tests of all packages, built once with the recorded mouse, then up to four programs at a time, but only two that
   open windows, with three tests at a time in each: more of them make the screen of whoever works there stand still.
   Those that measure time run last and alone. Each file in a `tests` folder must have run at least one test, since
   cargo leaves one out without a word when a feature is missing.
2. Clippy in the shapes that are built: the tests, the programs as released, and the trial on the mouse. Then clippy and
   the tests of `tools/discovery/probe`, the tool of the guide to adding a mouse.
3. `cargo fmt --check`; source and other text files are UTF-8 with no double-encoded characters (UTF-8 once read as
   Windows-1252).

It also looks that the settings, backups and Windows entry of the person at the computer are the same before and after.

`-Compare <old.exe>` tells whether this state starts slower or takes more memory than an older build. `-Hardware` adds
the trial on the mouse that is attached, with no other Myelin Mouse and no Synapse open: it reads everything, saves a
backup, writes back every value that is there, sets the sleep timer to its longest (the mouse sleeps once nobody has
moved it that long, whatever the computer sends; PROTOCOL.md), drives the program through its screens, reads again and
compares (the battery excepted), and puts the backup back. The backup is removed only once the mouse is as it was;
otherwise the last lines name it, and the command that puts it back. `crates/app/tests/care.rs` rehearses this on the
recorded mouse at every check. `-Hardware -Only trial` leaves the check out, and refuses unless the whole of it has
passed on the same commit and no file has changed since. `-WithHands` adds the step in which the mouse falls asleep and
is woken; the output says when to move it.

`-Screen` opens the program on the visible screen, with the recorded mouse, and uses it for a few minutes with the
real pointer and keyboard. Beside the program itself it presses only its icon in the taskbar, and the arrow there that
hides it; it ends when somebody moves the mouse. Everything else runs on a desktop that nobody sees, where Windows
draws no menus and no press goes through its title and scroll bars: a change to windows, menus or the keyboard's way
through them is tried with it too.

**The release build**, `installer\build.cmd`, makes one file, `dist\MyelinMouse-<version>-setup.exe`:

1. `tools\release.ps1` builds the program without `dev-faults` and without `recorded`. It fails if the program holds a
   mark of either, a path of the computer it was built on (they are replaced while building), a library that reaches a
   network or that Windows does not have (Microsoft's C runtime is linked in), or another version than `Cargo.toml`. It
   also runs the test that a release has no development section, which the local check cannot, as it builds with
   `dev-faults`.
2. `tools\licences.ps1` gathers the licence text of every crate and font in the program, and fails when one has none
   that it knows.
3. Inno Setup packs `dist\MyelinMouse` with `installer\setup.iss`: into Program Files for everyone, over an installed
   version in place. It asks an open program to close the way Windows does (`WM_QUERYENDSESSION`, `WM_ENDSESSION`), so a
   change to the mouse that has begun is finished first, and starts it again as it was, in its window or in the tray.
   Removing asks whether the settings and backups go too.

## Facts checked on the mouse

In addition to PRODUCT.md's list (facts 1–10):

11. **Which Razer processes send to the mouse on their own** with Synapse closed (section 9). Watched in the exchange
    log for replies that belong to no request of ours, with the Chroma SDK services running: none seen in a restore of
    63 exchanges, every answer its own request's; one session's evidence, so the retry on a leftover answer stays.
12. **The process name of a running Synapse 4** (expected `RazerAppEngine.exe`), checked by starting Synapse once with
    the mouse untouched. Tried by hand: Myelin Mouse saw Synapse start and stop. Which name of the list it matched was
    not recorded.
13. **That `hidapi` opens the control interface directly,** without a fallback to a query-only handle. Confirmed:
    the core opens it directly; the query-only handle stays documented, not built, unless it is needed.

## Choices made, and what was set aside

| Choice | Why | Set aside |
|---|---|---|
| Mice described as data files, embedded at build | A new mouse without code; validated before it can run | Loading mouse files at run time from a folder: possible later, but then a broken file is found by the user, not the build |
| Features as Rust modules behind a trait, in a registry | One file per feature, the safety rules cannot be skipped | Plug-ins loaded from DLLs or scripts: a security and support burden for no current need |
| One worker thread owns the connection | Serial access is the protocol's rule; a thread makes it structural | A mutex shared by callers: works, but every caller can block on the mouse |
| `hidapi` for the transport | Verified on this mouse | Raw Windows HID calls: kept as the fallback if fact 13 fails |
| A window drawn with Windows' own functions | One process, the first picture at once, no library to wait for (VISION.md) | A browser engine: quick to write for, heavy to run. A toolkit: its own look, its own start |
| English texts where they are used | One language, so no key between a text and its place | Files of strings in several languages |
| The window destroyed when closed | In the tray the program keeps nothing it does not need | Hiding it: everything of the window stays in memory all day |
| A setup that installs for everyone | The program lies where no other program may change it, and has one place for updates | A portable file: it is moved, and *Start with Windows* points to nothing |
