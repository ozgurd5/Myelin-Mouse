# Protocol: the verified commands

Razer has not published how its mice are configured, so this was worked out on the hardware: send a request, read
the answer, see what changed. This file lists **only what has been verified on a real mouse**, the Razer Basilisk V3
X HyperSpeed (`1532:00B9`). It is the authority for every byte Myelin Mouse sends: each feature module's commands are
checked against it, and where the code and this file disagree, the mouse settles it and both are fixed.

Numbers written `0x..` are hexadecimal, as the hardware uses them. How the commands were found, and the mistakes made on
the way, are in [DISCOVERY.md](DISCOVERY.md).

## Contents

- [The channel](#the-channel)
- [The Bluetooth channel](#the-bluetooth-channel)
- [The report](#the-report)
- [Status codes](#status-codes)
- [Commands](#commands)
- [Lighting effects](#lighting-effects)
- [Button mappings](#button-mappings)
- [Answered but not understood](#answered-but-not-understood)
- [Rules the hardware taught](#rules-the-hardware-taught)
- [Proven through Myelin Mouse](#proven-through-myelin-mouse)
- [Verifying a new command](#verifying-a-new-command)

## The channel

- **Where:** the HID interface `MI_00` of the USB receiver, the only one with a feature report (91 bytes). The mouse
  is found by vendor id, product id and interface number, then confirmed by reading its firmware version; a device
  path is never written down.
- **How:** set a feature report (a report id `0x00`, then the 90-byte report), wait about 15 ms, get a feature report
  (91 bytes) and drop its first byte. A shorter wait reads the answer to the previous request.
- **Opening:** `hidapi` opens the interface directly; a query-only handle is not needed (ARCHITECTURE.md, fact 13).
- **Not the HID channel over Bluetooth:** paired over Bluetooth, the mouse is HID vendor `068E`, product `00BA`, and
  every one of its HID collections refuses the feature report ("Incorrect function", tried with the firmware and
  battery reads on 6 December 2026). Over Bluetooth it has a channel of its own, below.

## The Bluetooth channel

Tried on 6 December 2026, on this mouse over Bluetooth, Razer's drivers installed, Synapse closed. The
service and its framing were found by the OpenSnek project (`docs/protocol/BLE_PROTOCOL.md` in its repository); what
is listed here is what this mouse answered.

- **Where:** the GATT service `52401523-F97C-7F90-0E7F-6C6F4E36DB1C`. Requests are written (with response) to the
  characteristic `52401524-…`; answers arrive as notifications on `52401525-…`, once notifications are switched on in
  its client configuration descriptor. Windows' own Bluetooth LE API reaches it from an ordinary program.
- **A read:** 8 bytes, `[request id, 00, 00, 00, k0, k1, k2, k3]`, the request id chosen by the caller.
- **The answer:** a 20-byte header frame, `[request id, payload length, 00 ×5, status, …]`, then the payload in
  further 20-byte frames, cut to the payload length. A frame's bytes past what it carries are leftovers of earlier
  frames, never data. Status `02` is done, `03` is failed, `05` is not supported.
- **Unasked frames:** when notifications are switched on, a frame with request id `01` and status `03` arrives first;
  answers are matched by request id, so it is ignored.
- **Reads that answered** (values equal to the receiver's at the same time):

| Key | What | Answer |
|---|---|---|
| `05 81 00 01` | Battery | 1 byte, 0–255 (`66` while the receiver read 39–40%) |
| `05 80 00 01` | Battery status | 1 byte (`01` on AA batteries; meaning not known) |
| `05 84 00 00` | Sleep timer | u16 little-endian seconds (`2C 01` = 300) |
| `05 82 00 00` | Low power level | 1 byte (`0D`, as the receiver reads it) |
| `0B 84 01 00` | DPI stages | `[active, count]`, then per stage `[id, x u16 LE, y u16 LE, 00, 00]`, the last stage a byte short |
| `0B 81 00 00` | Current DPI | `[x u16 LE, y u16 LE, 00, 00]` (`40 06 40 06 00 00` = 1600) |
| `01 82 00 00` | Device mode | `[mode, 00]` (`00 00`, normal) |
| `00 81 00 00` | Firmware version | 4 bytes, `01 00 05 00`; the first two are the receiver's `[major, minor]`, shown `1.0` as there. `01 81 00 00` answers `05`, not supported |
| `10 85 01 01` | Wheel brightness | 1 byte (`FF`) |
| `01 83 00 00` | Serial | 22 bytes |
| `08 84 00 <control>` | Button mapping, the default layer of profile 1 | 16 bytes: `[control, layer]`, then two 7-byte actions interleaved byte by byte; the default layer's action is the bytes at 2, 4, … 14, `[type, length, parameters…]` exactly as the receiver gives it after `[profile, control, layer]`, for all nine controls. The other action (the bytes at 3, 5, … 15) is not used; it is the DPI cycle on the top button and HyperShift on its own control, so likely the HyperShift layer. `08 84 01 <control>`, OpenSnek's key, answers `03` on this mouse |
| `10 83 01 01` | Lighting effect of the wheel, stored | 10 bytes: the receiver's effect bytes after `[varstore, led]`, padded with zeros (`03 00 …`, spectrum). `10 83 00 01` answers the same. The receiver reads it too (`0F/82`, below) |
| `10 84 00 00` | (OpenSnek's static color read) | status `03`; the color is part of the effect read above |

Read and answered, their meaning not known: `00 80` (`40 41 43`), `00 83` (`14`), `01 80` (`40 81 C2 C3 46`), `01 84`
(`04`), `01 86` (`00 00 00`), `01 8A` (`00`), `01 8C` (`01`), `03 80`, `03 82` and `03 89` (`01`), `05 80 00 00`
(5 bytes), `05 87` (empty), `05 8B` (`00`), `0B 82` (the five stages' X and Y, 30 bytes), `0B 83` (`03`, the active
stage), `10 80 00 01` (`01`), `10 82 00 01` (`00 01 02 03 05 08`). Every other read of classes `00` and `01` from `80`
to `9F`, and of classes `02` to `07` and `0B` from `80` to `8F`, answered `05`, not supported.

- **A write:** the 8-byte header `[request id, payload length, 00, 00, k0, k1, k2, k3]` as its own write, then the
  payload in writes of at most 20 bytes. The answer is a header frame with status `02` and payload length 0.
- **Writes proved** by writing back the value already there, then reading it again (6 December 2026, each answered
  `02` and read back unchanged):

| Key | What | Payload |
|---|---|---|
| `05 04 00 00` | Sleep timer | u16 little-endian seconds |
| `10 05 01 00` | Wheel brightness (read with `10 85 01 01`) | 1 byte |
| `0B 04 01 00` | DPI stages, with the active stage | 38 bytes: the 36 read, then `00 00` (the last stage's marker and a final byte, as OpenSnek writes them) |
| `05 02 00 00` | Low power level | 1 byte |
| `0B 01 00 00` | Current DPI (read with `0B 81 00 00`; not in OpenSnek's notes) | 6 bytes, as read; the stages read did not change |
| `08 04 01 <control>` | Button mapping, the default layer of profile 1 (read with `08 84 00 <control>`) | 10 bytes, the receiver's arguments exactly: `[profile, control, layer, type, length, parameters…]`; tried on the thumb's back button |
| `10 03 01 01` | Lighting effect of the wheel, stored (read with `10 83 01 01`) | 10 bytes: the receiver's effect bytes after `[varstore, led]`, padded with zeros |

- **Changes made through the app** (6 December 2026, then put back, each read back from the mouse): the sleep timer
  330 s, the low power level 14, the brightness 254, stage 1 at 450 DPI, stage 2 active (the current DPI followed),
  four stages instead of five. Going back from four stages to five needed the fix below.
- **The report rate is not on this channel.** Over Bluetooth the mouse reports 114 to 115 times a second whatever its
  report rate is set to (counted from Windows' raw input on 6 December 2026; 1000 through the receiver), a pace the
  Bluetooth link sets. No read answers with it: with the rate set to 500 Hz through the receiver, every read listed
  above that answered at 1000 Hz was read again over Bluetooth, and none of the unexplained ones changed (`00/05`
  and `01/05` answer `05`, not supported); set to 125 Hz, the mouse still reported 114 to 115 times a second over
  Bluetooth. So Myelin Mouse shows it as the receiver's alone.
- **Falling asleep while storing a write loses settings.** Over Bluetooth, when the mouse falls asleep with a write
  still being stored (one in flight, or one a few seconds before), it wakes with a group of its settings at the
  factory's: the button mapping, the brightness (85) and the lighting effect together, or the low power level (77).
  Seen four times on 6 December 2026, three of them made on purpose (the brightness written back every 300 ms with
  the sleep timer at 60 s); five wakes with no write before them changed nothing, and the same trial through the
  receiver changed nothing. Myelin Mouse writes back what was lost (ARCHITECTURE.md, the worker).
- **Every lighting effect written** (6 December 2026, each read back with the same bytes, then spectrum put back as it
  was): off, static red, breathing green, spectrum, wave `04 01 28`, reactive blue at speed 2.
- **The stages write carries every slot**, whatever the count: `[active, count]`, five slots of seven bytes, the last
  one's final byte, and a final `00`, 38 bytes. The slots past the count keep what the mouse holds in them. Holding
  fewer than five, the mouse reports only the slots it holds, so a slot it does not report is written with the last
  stage given (never 0 DPI).

Not sent, and never to be: the device mode write (`01 02 00 00`); OpenSnek saw the radio misbehave after it.

## The report

```
[0]      status              0x00 in a request; the answer's status in a reply
[1]      transaction id      0x1F on this mouse
[2..3]   remaining packets   0x0000
[4]      protocol type       0x00
[5]      data size           how many argument bytes the command carries
[6]      command class
[7]      command id          bit 7 set: a read
[8..87]  arguments           80 bytes
[88]     checksum            XOR of bytes 2..87, both included
[89]     reserved            0x00
```

An answer belongs to a request when its class and id are the request's; anything else is a leftover from an earlier
exchange and is asked for again. All button mappings are read with one command, so there the control in the answer is
compared as well.

## Status codes

| Status | Meaning | What Myelin Mouse does |
|---|---|---|
| `0x01` | Busy. A write answered busy is usually applied, but not always: sent while the mouse still stores an earlier write, it can be dropped. A read answered busy carries no value, only zeros or the request's own bytes | For a write, reads the value back as always; if it differs and the write was answered busy, sends it again after 150 ms, four sends at most, and then reports that it was not kept. Asks a read again every 50 ms, up to 20 times |
| `0x02` | Done | Accepts it |
| `0x03` | Failed | Tries again, up to 5 attempts 10 ms apart |
| `0x04` | No answer: the receiver replied, the mouse did not (asleep, off, out of range) | Never tries again: a sleeping mouse gives the same answer every time. Reported as the mouse, not the command |
| `0x05` | Not supported | Reported; an unknown read changes nothing |

Every command answers `0x04` while the mouse sleeps, the firmware read included, and answers normally once it is
moved; nothing else needs to change but one: **the battery reads full (255) right after the mouse wakes or comes onto
a connection**, until it has measured it. Over Bluetooth, four wakes on 6 December 2026: the first read after each
gave `FF`, the next, 2 to 3 seconds later, the true level (`6D` to `70`); through the receiver, the first read after
the mouse came over from Bluetooth gave 100% as well. Myelin Mouse reads a full battery again within 10 seconds of a
connection instead of showing it.

## Commands

`varstore` is `0x01`. The wheel's light is LED `0x01`. Profile `1` is the active profile stored on the mouse.

| Setting | Read | Write | Size | Arguments |
|---|---|---|---|---|
| Firmware version | `00/81` | — | `0x02` | answer `[major, minor]`, shown `1.0` |
| Serial number | `00/82` | — | `0x16` | answer: ASCII |
| Device mode | `00/84` | **never** | `0x02` | `0x00` normal, `0x03` driver. The write, `00/04`, is refused by the write guard |
| Report rate | `00/85` | `00/05` | `0x01` | `0x01` = 1000 Hz, `0x02` = 500 Hz, `0x08` = 125 Hz |
| DPI | `04/85` | `04/05` | `0x07` | `[varstore, X hi, X lo, Y hi, Y lo, 0, 0]` |
| DPI stages | `04/86` | `04/06` | `0x26` | `[varstore, active, count]`, then 7 bytes per stage: `[index, X hi, X lo, Y hi, Y lo, 0, 0]`. Indexes and `active` count from 1 |
| Button mapping | `02/8C` | `02/0C` | `0x0A` | `[profile, control, layer, type, length, parameters…]`; see below |
| Brightness | `0F/84` | `0F/04` | `0x03` | `[varstore, led, level 0–255]` |
| Lighting effect | `0F/82` | `0F/02` | varies | `[varstore, led, effect, …]`; see below |
| Battery | `07/80` | — | `0x02` | answer `[1]` is the level 0–255 |
| Sleep after | `07/83` | `07/03` | `0x02` | seconds, big-endian, 60–900 |
| Low power mode from | `07/81` | `07/01` | `0x01` | battery level 0–255 |

Levels 0–255 are shown as percentages: `percent = round(level × 100 / 255)`, and back
`level = round(percent × 255 / 100)`; a level read from the mouse survives the trip both ways.

## Lighting effects

Class `0F`, id `02`. The data size is set per effect and is not the count of meaningful bytes.

| Effect | Size | Arguments after `varstore, led` |
|---|---|---|
| Off | `0x06` | `0x00` |
| Static | `0x09` | `0x01, 0, 0, 0x01, R, G, B` |
| Breathing | `0x09` | `0x02, 0x01, 0, 0x01, R, G, B` |
| Spectrum | `0x06` | `0x03` |
| Wave | `0x06` | `0x04, 0x01, 0x28` (direction `0x01`, the only one ever sent; speed `0x28`) |
| Reactive | `0x09` | `0x05, 0, speed 1–4, 0x01, R, G, B` |

**Reading it.** `0F/82`, size `0x0C`, arguments `[varstore, led]`, answers `[00, led, effect, …]`, the bytes of the table
above, and zeros after them: `00 01 01 00 00 01 2D D4 BF` is static in teal. All six were written and read back this way,
reactive at speeds 1 and 4, and so was a wave with direction `0x02`, written with size `0x0C` and all ten effect bytes.
The mouse took that one; what it looks like was not watched.

## Button mappings

The mouse's own remap command, `02/0C` and `02/8C`, data size `0x0A`, the same payload both ways:
`[profile, control, layer, type, length, parameters…]`. Layer `0` is the normal layer; Myelin Mouse reads and writes only
that one.

**Controls.** Nine, not numbered in a row:

| Control | What it is |
|---|---|
| `0x01` `0x02` `0x03` | left button, right button, wheel click |
| `0x04` `0x05` | the thumb buttons, back and front |
| `0x60` | the button on top, behind the wheel |
| `0x39` | the HyperShift button |
| `0x09` `0x0A` | the wheel turned up, the wheel turned down |

**Action types** verified by pressing the control:

| Type | Action | Parameters, as written |
|---|---|---|
| `0x00` | nothing | length 0 |
| `0x01` | mouse button | length 1: `1` left, `2` right, `3` middle, `4` back, `5` forward |
| `0x02` | keyboard key | length 2: `[modifiers, HID key code]`. Modifiers: ctrl `0x01`, shift `0x02`, alt `0x04`, Windows `0x08`; the right-hand keys `0x10`, `0x20`, `0x40`, `0x80` |
| `0x0A` | media and apps | length 2: a HID consumer usage, big-endian |
| `0x0C` | HyperShift | length 1: `0x00`. Written back as it was and read back identical; what holding it does with Myelin Mouse alone is not known yet |

**Media and apps codes.**

| Code | Action | How it is known |
|---|---|---|
| `0x00CD` | Play / pause | read off the mouse as shipped |
| `0x00E2` | Mute | read off the mouse as shipped |
| `0x00E9` | Volume up | read off the mouse as shipped |
| `0x00EA` | Volume down | read off the mouse as shipped |
| `0x018A` | Mail | written and pressed: Windows opens its mail handler, a browser when there is no mail app |
| `0x0223` | Browser home | written and pressed |
| `0x0192` | Calculator | written and pressed |
| `0x0221` | Search | written and pressed |
| `0x00B5` | Next track | reported working; not yet pressed after a Myelin Mouse write |
| `0x00B6` | Previous track | reported working; not yet pressed after a Myelin Mouse write |
| `0x00B7` | Stop | reported working; not yet pressed after a Myelin Mouse write |

**Scrolling.** A wheel direction mapped to "mouse button" with its own control number (`0x09` → button 9, `0x0A` →
button 10) scrolls; that is the value it ships with and the value that gives scrolling back. Mapping anything else to
a wheel direction replaces scrolling that way, once per notch.

**Reading a mapping.** For media and keyboard actions the mouse reports length 1 but carries two bytes. Decoding
trusts the type, not the length; writing always gives the true length. An action of a type Myelin Mouse does not know is
kept as its raw bytes and written back unchanged.

## Answered but not understood

Nothing here is sent by the app. It is kept so that nobody has to find it again, and because another mouse may explain
it. The guesses are guesses.

**The list of controls** is understood, but the app does not need it, as the mouse file names the controls: `02/84`,
size `0x10`, answers `[count, control, control, …]`, nine on this mouse. Its numbers are not in a row, so read the
list instead of counting up.

**Reads.** Through the receiver, every id from `80` to `8F` was asked in every class from `00` to `0F`. The size asked
with does not seem to matter on this mouse: the reads tried with several answered alike. An id it does not know is
answered `0x05` in most classes, but `0x03`, failed, in `04`, `05`, `0B` and `0F`.

Understood by comparing them with the verified reads, and not used by the app:

| Read | What it answered | What it is |
|---|---|---|
| `04/83` | The same bytes as `04/86` | The DPI stages |
| `04/84` | `00 03` with stage 3 active | The active stage, as over Bluetooth (`0B 83`) |
| `04/82` with `[varstore, stage]` | `01 01 01 90 01 90` for stage 1, `01 02 03 20 03 20` for stage 2 | One stage's DPI |
| `00/87` | `01 00 05` | The firmware version, longer: the same bytes as over Bluetooth |
| `0F/81` | `00 00 01 02 03 05 08` | The numbers of the effects, as over Bluetooth (`10 82`) |

With no known meaning:

| Read | What it answered | Guess |
|---|---|---|
| `00/83` | `01 2C` | 300, which was also the sleep timer's value |
| `00/86` | `00 00` | — |
| `00/8D` | `01 00` | — |
| `00/8E` | `00 01` | Moves together with the report rate; what it adds is not known |
| `02/82` | `08 1C 08 1C` | Limits of some kind |
| `02/8E` with `01 01` | `01 01` | — |
| `04/80` | `03` with stage 3 active | The active stage once more |
| `05/80` `05/81` `05/8A` | `01`, `01 01`, `01` | Profiles kept in the mouse |
| `07/82` | `55` | — |
| `07/85` | `00 0A 73`, `00 0A 8E` a minute later, battery at 27% | The battery's voltage: 2675 and 2702 mV |
| `07/88` `07/8D` | `00 01`, `00 00 18 01 27 01 13 3F` | — |
| `0B/80` `0B/85` `0B/8B` `0B/8E` | `01 04`, `00`, `00 04`, `04 00 00 00 00 13` | — |
| `0F/80` `0F/85` | `01 19 03 01 01`, `00 FF FF FF FF` | Lighting |

**Action types** never tried by pressing. The guesses come from a report to the OpenRazer project, not from this mouse:

| Type | Guess | How to settle it |
|---|---|---|
| `0x03` | Macro | Needs a stored macro first |
| `0x04` | Switch profile | Watch for the light and the DPI changing together |
| `0x05` | DPI | Read the DPI before and after a press |
| `0x06` | DPI stage. Found on this mouse, on the top button's second layer | The same |
| `0x07` | Start a program | |
| `0x08` | HyperShift while held | |
| `0x0B` | Double click | One press, two clicks |
| `0x0E` | — | Found on this mouse, on the second layer of both wheel directions: `68 00 14` and `69 00 14` |

**The second layer.** `02/8C` and `02/0C` with layer `1` read and write a second action for each control; writing back
what was there was proven on all nine. Whether the mouse itself switches to it while HyperShift is held, or waits for
software to do it, is not known. The button doing nothing when pressed alone says nothing about it, as Ctrl alone does
nothing either. The test is one press: a letter on another control's second layer, HyperShift held, that control
pressed.

## Rules the hardware taught

- **Never send device mode `0x03`.** It stops the physical DPI button working on this mouse. The write guard refuses
  the mode write with any argument.
- **The checksum covers bytes 2..87.**
- **The mouse validates nothing in a mapping and almost nothing else.** It stores any button encoding, and the low
  power threshold takes every level from `0x00` to `0xFF`. Acceptance proves a command exists; only the effect proves
  an encoding. Myelin Mouse's limits (low power from 1%, sleep 60–900 s) are its own.
- **A keyboard mapping written with length 1 sends a modifier and no key**, and is stored without complaint.
- **The keyboard remap commands `02/0D` and `02/8D` answer "not supported"** on this mouse.
- **Settings live in the mouse.** A write survives closing the app, rebooting and unplugging; know the value before
  changing it.
- **After a write the mouse is busy, and a busy read has no value.** In an automated trial of the app (5 December 2026,
  20:10), about 100 ms after a write the mouse answered every exchange with status `0x01` for a while: writes were
  applied (the value read later is the one written), but reads carried zeros or the request's own bytes. Of 200
  exchanges logged, 27 reads were answered busy, every one without a value, and no read answered `0x02` without one.
  Taking those zeros as values made readbacks report 0 minutes, 0 DPI and buttons doing nothing, and an earlier run of
  the same trial (06:44 that morning) was put down to the mouse falling asleep; the bytes of the later run show it was
  this. Myelin Mouse now asks a busy read again (status codes above). The mouse also sleeps after its sleep time without
  physical use; traffic from the host does not keep it awake, and every command then answers `0x04`. A DPI or stage list
  holding 0 is still refused as untrusted (no mouse holds one).
- **A write answered busy can be dropped.** On 7 December 2026, through the receiver, the low power level was written
  one up and, as soon as that read back, written back (what Undo does), every 20 seconds for 14 minutes through the
  app. In one round of 41 the write back, sent 137 ms after the first write and 20 ms after a read that answered
  `0x02`, was answered `0x01` and not kept: the read-backs after it answered busy twice, then `0x02` with the first
  write's value (`07/01` with `0d` answered busy; `07/81` then read `0e`). The hardware check had failed the same way
  that afternoon on the sleep timer, the report rate, the brightness, the stages and a button, each an Undo or a
  write right after another. Taking a busy write as kept was the earlier rule; Myelin Mouse now sends such a write again
  when its read-back differs (status codes above). Writing the same whole value again is the same write.

## Proven through Myelin Mouse

First through the core (5 December 2026), with Razer Synapse closed and Razer's background services running:

- **Every readable setting above reads** through the core: stages, current DPI, report rate, the nine mappings,
  brightness, battery, sleep after, low power level, firmware, serial and mode.
- **Backup and restore change nothing.** A backup of the 14 settings that could be put back then (the lighting effect
  was not read yet), then a restore that wrote each one back through the write guard (read before, write, read back),
  then a full read: identical to the read before. The exchange log held 63 exchanges, every answer belonging to its own
  request, no attempt repeated, and no device mode write. `tools/check.ps1 -Hardware` repeats this.
- **No stray exchange was seen** with Razer's services running (ARCHITECTURE.md, fact 11); this is one session's
  evidence, and the retry on a leftover answer stays in place.

Then by an automated trial of the program on the mouse (the same day):

- **The stages write and the DPI write** change a stage's value, the active stage, the number of stages (removing one,
  adding one back) and separate horizontal and vertical values; each was read back as written and undone.
- **A stage holds any whole DPI**, not only the 50-step of the slider: a stage written 10 DPI off the step read back
  exactly (PRODUCT.md, fact 2).
- **The report rate write** changes 1000 Hz to 500 Hz and back, each read back.
- **The lighting effect write** was accepted for every effect (off, static, breathing, spectrum, wave, reactive), with
  preset, typed and hue-slider colors and a change of the reactive speed, each
  read back. What the light does with each is seen by eye, not by this trial.
- **The brightness write** changes the level and back, each read back.
- **The button mapping write** on the top button: a media code, a mouse button, a key from the list with Ctrl held
  (Ctrl + F13), a recorded shortcut (Alt + Page Down) and nothing, each read back as written and undone; wheel down to
  nothing and back to scroll; the HyperShift button to the HyperShift type (`0x0C`) and back to its media code. Each
  read back as written. Pressing them is not part of this trial.

## Verifying a new command

1. **Read first.** A read (id with bit 7 set) that the mouse does not know answers `0x05` and changes nothing.
2. **Prove a write exists by writing back what is there.** Read the value, write it unchanged, check the status, read
   it again and compare.
3. **One probe, one unknown.** Settle an encoding on a control whose meaning is known before probing an unknown
   control with it.
4. **Confirm the effect, not the acceptance.** Press the button, watch the light, measure the pointer.
5. **Record it here** with the bytes sent and received, and add a byte test to the feature module that uses it.
