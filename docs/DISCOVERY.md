# Discovery record

How Myelin Mouse found what it knows about the mouse and the computer around it: the methods, the tools, the evidence,
and the mistakes made on the way. Whoever brings another mouse to Myelin Mouse will meet the same questions and can fall
into the same traps: [ADD_YOUR_MOUSE.md](ADD_YOUR_MOUSE.md) is the guide for that (VISION.md, K6), and this file the
full record behind it. The facts themselves, byte by byte, live in [`PROTOCOL.md`](PROTOCOL.md); this file says how they
were reached.

## Contents

- [Ground rules](#ground-rules)
- [Methods](#methods)
- [What each finding took](#what-each-finding-took)
- [Mistakes made, and their lessons](#mistakes-made-and-their-lessons)
- [Sources](#sources)
- [Tools](#tools)

## Ground rules

These come before any method; each was learned the hard way (PROTOCOL.md, rules the hardware taught).

- **A setting written is kept by the mouse** through closing the app, a restart and unplugging. Back up everything
  before the first write, and know how to put each value back.
- **Reads are safe, writes are not.** A read the mouse does not know answers "not supported" and changes nothing, so
  an unknown area is mapped with reads first.
- **A write is proven by writing back the value already there**, then reading it again (PROTOCOL.md, verifying a new
  command).
- **Some writes are never sent**, even to prove them: device mode `0x03` on the receiver, `01 02 00 00` over
  Bluetooth.
- **One program talks to the mouse at a time.** Close Synapse, do not run the command-line tool while the app holds
  the mouse, and over Bluetooth leave Windows its 10 seconds between two programs (below).

## Methods

1. **Reads first, then compare across channels.** Over Bluetooth, every key that answered was read at the same moment
   through the receiver too; a value equal on both says what the key is. The button read's layout (two actions
   interleaved, the default layer at the even offsets) came from setting a button to something distinctive through
   the receiver and finding those bytes in the Bluetooth answer.
2. **Write back the value already there**, one command at a time, before ever writing a new value.
3. **Measure the effect, not the acceptance.** The report rate over Bluetooth was taken from Windows' raw input (reports
   per second while the mouse moves), not from what the mouse said it was set to: 114–115 a second at every setting.
   The pointer's speed was taken as pixels moved per count reported, on both connections, which showed that Windows'
   "Enhance pointer precision" multiplies Bluetooth's fewer, larger reports more.
4. **Reproduce a fault on purpose before fixing it.** The Bluetooth settings reset was produced three times by design
   (the sleep timer at 1 minute, a write of the value already there every few hundred milliseconds until the mouse
   slept, then a read after waking), and the same run through the receiver showed nothing, before the repair was
   built.
5. **Reproduce under the real timing.** A fault the app showed did not appear with the command-line tool, which reads
   between writes; it appeared only when a script drove the window itself, writing and undoing as
   fast as a person does.
6. **Let the probe ride on normal use.** A probe that runs for a quarter of an hour in the background, logging each
   round and saving the app's Diagnostics log whenever a round fails, needs nothing from the person at the mouse. Asking
   them to move, switch or watch the mouse again and again is the last resort, and then all at once.
7. **Test a guess against data before acting on it.** Twice in one afternoon a plausible cause (an empty battery, then
   a mouse lying still) was wrong; reading the battery and logging how long the mouse had been still settled each in
   minutes.
8. **Look at what is installed, not at what should be.** Which drivers sit on which device, and whether they run, came
   from the device tree and the service manager (below), not from the names of the packages.
9. **Sweep every read.** Every class from `00` to `0F` with every id from `80` to `8F`, reads only. That is how the
   button mapping command was found on this mouse, which other projects had not used. `probe snapshot` does it.
10. **Use Synapse as an oracle.** Take a snapshot, change exactly one setting in Synapse, close Synapse, take another
    and compare: the line that differs owns the setting. That tied `00/8E` to the report rate. One setting at a time,
    and never a snapshot while Synapse runs.
11. **Read what Synapse wrote down.** Its log of each mouse (`%LOCALAPPDATA%\Razer\RazerAppEngine\User
    Data\Logs\products_<product id in decimal>_mw {…}.log`) holds its whole picture of the device (`Loaded
    deviceData`), the presses it acts on in the mouse's place (`unsupportedmapping`), and the settings it sends (`set
    dpi`, `set polling rate`, `set calibration`, `set OBM`). A hint, not proof: this mouse has no cable, yet its data
    there holds a separate wireless report rate.

## What each finding took

Each line names the finding (PROTOCOL.md has its bytes) and the evidence that settled it.

| Finding | How it was settled |
|---|---|
| The HID channel refuses the feature report over Bluetooth | `btprobe`: two harmless reads sent to each Bluetooth HID interface; every one refused |
| Razer's Bluetooth LE service answers the same commands under other keys | The OpenSnek project's description of the service; then `gattprobe` reads, each compared with the receiver's answer at the same moment |
| Button mappings and the lighting effect over Bluetooth | A distinctive value set through the receiver, found again in the Bluetooth answer; each write proven by writing back the receiver's own bytes, each effect written and read back |
| The report rate is the receiver's alone | `ratecount` counted 114–115 reports a second over Bluetooth with the rate at 1000 and at 125; no Bluetooth read changed when the rate changed |
| The Bluetooth sensitivity difference | `ratecount` with the pointer's movement: 0.72 pixels per count through the receiver, 1.84 over Bluetooth at the same hand speed, with Windows' pointer precision on. Windows' own curve (`SmoothMouseXCurve` and `SmoothMouseYCurve`, read by the counts in one report) accounts for all of it: 0.72 at 1000 reports a second is 1.82 at 114.5. The ratio changes with the hand's speed (at 1600 DPI, 1.7 times at half an inch a second, 2.7 at 2, 1.4 at 16), so no single DPI makes the two alike; with pointer precision off, a count is one pixel on both |
| With pointer precision off, the size of a report does not matter | Windows' own input injection: 240 counts sent as reports of 8, 24 and 60 counts moved the pointer exactly 240 pixels each time, twice. This was injected movement, not the mouse on its two connections; reports of a single count could not be measured cleanly |
| The first battery read after a wake says 255 | A script reading the battery every second after each wake; the true level came 2–3 s later, on both connections |
| Falling asleep while storing a write resets settings, over Bluetooth only | Writes left in flight while the mouse fell asleep, 3 times on purpose, with every value compared after it woke; the same through the receiver changed nothing |
| Windows will not open the Bluetooth service for about 10 s after a program releases it | The hardware check failing to open it right after the command-line tool; a wait of 10 s always cured it |
| Traffic from the computer does not keep the mouse awake | The mouse slept in the middle of an automated trial when nobody touched it; the hardware check now holds the sleep timer at 15 minutes. Seen again through the receiver: with that timer and nobody at the mouse it fell asleep while every setting was read every 2 minutes, and further reads did not wake it |
| A write answered busy can be dropped | Through the app, a write and its undo every 20 s, 41 rounds over 14 minutes: one write back, sent 137 ms after the first write, answered busy and not kept, caught in the Diagnostics log |
| Razer's drivers sit only on this mouse's own devices | The device tree's filter properties per device (`Get-PnpDeviceProperty`), and the mouse and keyboard classes' filter lists, which hold no Razer entry |
| Uninstalling Synapse removes Razer's drivers too | The driver packages listed before and after Razer's own uninstaller: 11 of 12 gone, every device of the mouse on Windows' own drivers at once |
| Myelin Mouse works the same with and without Razer's software | `check.ps1 -Hardware` passed in each of four states, through the receiver and over Bluetooth (7 December 2026): with Synapse's services and drivers, with the drivers and no Synapse, with nothing of Razer's, and in the half state Razer's uninstaller leaves before a restart. Each time: read, back up, restore, the whole trial of the app, the mouse left as it was. The drivers were backed up first and put back with `tools/razer-drivers.ps1` |
| Windows puts Razer's driver packages back on its own, and the Bluetooth one opens Razer's Synapse installer | The night after every Razer driver package was removed, `rz00b9dev.inf` and `rz00badev.inf` were back in the driver store, installed by Windows with no Razer program running (8 December 2026, the packages' dates in `C:\Windows\INF`). Neither loads a Razer kernel driver: the receiver's HID node uses Windows' `HidUsb` and the Bluetooth mouse `mouhid`, with no filter, and `RzCommon` and `RzDev_*` stay stopped. The Bluetooth package carries Razer's installer wizard (`RzS3WizardPkg` in `Program Files (x86)\Razer`): when the mouse next came onto Bluetooth (17 December 2026), Windows' device install (`setupapi.dev.log`, "Hardware initiated") unpacked the Synapse installer and opened it. Closed, it had fetched only Razer's list of download addresses and installed nothing (its log in `%ProgramData%\Razer\Installer\Logs`) |
| A removed driver leaves its service entry behind | After the packages were deleted and the computer restarted, `RzCommon`, `RzDev_00b9` and `RzDev_00ba` were still listed as kernel driver services, stopped, attached to no device (`sc query`, and each device's filter properties) |

## Mistakes made, and their lessons

- **"The mouse cannot report its lighting effect" stood in every document**, and the read that does (`0F/82`) was listed
  as answering all along, its meaning marked as a guess. It came out when the sweep was run again and the last bytes of
  one line were a color somebody had chosen. Lesson: "cannot" needs its own test. Look at every answer nobody
  understands while the mouse is set to something you would recognise.
- **Another driver's layout was taken for this mouse's.** OpenRazer reads the DPI stages one byte further on than this
  mouse puts them, and every wrong number still looked like a DPI. Lesson: a reference implementation is a guess about
  the hardware; the bytes the mouse sends are the fact.
- **Button remapping was written down as impossible**, because no other project did it on this mouse. A sweep of reads
  found it. Lesson: a missing feature says something about the other project, not about the mouse. Ask the mouse
  before writing "impossible".
- **A borrowed limit was believed, then half corrected.** The low power level was taken as 5–25% from another driver.
  The lower end was tried and found false; the upper end was left as it was, and was false too: the mouse takes every
  level. Lesson: when one end of a borrowed limit is wrong, try the other at once.
- **One probe asked two questions.** Two unknown controls were given two different byte layouts. One typed its letter,
  the other stayed silent, and the silence was written down as a finding. Lesson: settle the layout on a control you
  know, then try the unknown ones with it.
- **Seven of seven said yes.** A search for the action type that changes the DPI found that every one did: Synapse was
  running, putting its own settings back and answering the button itself. Lesson: a result that never says no is as
  suspect as one that never says yes. Close the other software, and read back your own preparation before trusting a
  press.
- **The wheel's directions looked like two spare buttons.** They ship as "mouse button 9" and "10", which Windows
  ignores. That is how the mouse says "scroll", and mapping anything else there stops the scrolling. Lesson: change a
  strange default and see what stops before calling it free.
- **A sleeping mouse was taken for a refused command.** The receiver answers in the mouse's place with status `0x04`,
  the same for every command. Lesson: "never heard it" and "refused it" are two answers; only one is about the
  command.
- **"The second button layer needs Synapse" was written as a fact**, from the HyperShift button doing nothing when
  pressed alone. So does Ctrl. Lesson: an observation that would look the same either way decides nothing.
- **Stopping a background task left its children running.** A stopped script's child processes went on writing an
  empty brightness value to the mouse about a hundred times and left its sleep timer at 1 minute. Lesson: after
  stopping a task on Windows, look for its child processes and end them by id.
- **A probe wrote with no value.** A script ran a Windows program with Unix-style paths, read nothing, and wrote that
  nothing. Lesson: a write script refuses to write when the value it read is empty.
- **The wrong device was measured.** The report counter counted the receiver because the mouse moved before it was
  switched to Bluetooth. Lesson: filter raw input by the device's own name.
- **The check deleted its own backup.** When the mouse did not answer after the trial, the hardware check threw away
  its working folder, the backup taken before the trial with it. Lesson: a backup outlives every failure path.
- **Repeated restores pruned the backup being restored from.** Myelin Mouse keeps the newest 20 backups and takes one
  before each restore, so a run of probes pushed out the morning's backup. Lesson: copy a backup you rely on out of the
  pruned folder first.
- **The WMI driver list said "Stopped" for drivers that were running.** Lesson: ask the service manager (`sc query`).
- **`pnputil /export-driver` exports only into a folder that exists**, and the backup script hid its error. Lesson:
  show a failing tool's own words.
- **A busy write was taken as kept**, a rule carried over from earlier probing. It held for months and then failed
  several times in one afternoon. Lesson: an assumption about the mouse is checked by reading back, every time.
- **A watcher looked for the connection on the wrong stream.** The command-line tool writes its "· receiver" or
  "· bluetooth" line to stderr; two background watchers threw stderr away and so never saw the mouse arrive, though it
  had been switched long before. Lesson: try a watcher's test by hand once, on the real output, before leaving it to
  wait.
- **A trial assumed where the mouse starts.** Once the check began holding the sleep timer at its top, the trial's
  "past the limit" step had nothing to change. Lesson: a trial step chooses its values from the value it finds.

## Sources

- **The OpenRazer driver** (github.com/openrazer/openrazer): documentation to be verified on the mouse, not a
  dependency.
- **The OpenSnek project:** Razer's Bluetooth LE service and its framing (`docs/protocol/BLE_PROTOCOL.md` in its
  repository).
- **USBPcap and Wireshark:** to capture the packets Synapse sends to the mouse.
- **The USB-IF HID Usage Tables:** keyboard key and media key codes.
- **Microsoft's HID documentation:** `HidD_SetFeature` and `HidD_GetFeature`.

## Tools

In `tools/discovery/`, but for the last; each says at its top what it does and what it writes, if anything. None is part
of the app. The local check looks only at `probe`, without a mouse: that it is clean and that its tests pass.

| Tool | What it does | Writes to the mouse |
|---|---|---|
| `probe/` | For a mouse on its receiver or cable, known to Myelin Mouse or not: `list` and `find` it, `snapshot` every read that answers, `diff` two snapshots, `read` one command, `same` to prove a write | Only `same --write`: the value already there |
| `gattprobe/` | Talks to Razer's Bluetooth LE service: `r:KEY` reads, `w:KEY:PAYLOAD` writes, `dis` reads the Device Information service, `watch` and `hammer` for sleep trials | Only what is given on its command line |
| `btprobe/` | Sends two harmless reads to each Bluetooth HID interface of the mouse | No |
| `ratecount/` | Windows raw input: reports per second per device, the first report after a moment, or (`watch`) when the mouse last reported | No |
| `tools/razer-drivers.ps1` | Lists, backs up, removes and restores Razer's driver packages | No (it changes the computer, not the mouse) |

The trials of a mouse that falls asleep, and the one with a write every 20 s, were driven by scripts of their own, which
are not kept; what they found stands above. `gattprobe`, `btprobe` and `ratecount` are built with `cargo build`, each in
its folder; how `probe` is built stands in the guide.
