# Features

Every feature Razer Synapse offers for this mouse (Basilisk V3 X HyperSpeed), with how feasible it is on our side
and which release it belongs to. The release order follows one rule: **start from what we know, leave the unknowns
that need discovery for last.**

## Contents

- [Tags](#tags)
- [Findings and their strength of evidence](#findings-and-their-strength-of-evidence)
- [Release plan](#release-plan)
- [Inventory](#inventory)
  - [Performance](#performance)
  - [Calibration](#calibration)
  - [Buttons](#buttons)
  - [Lighting](#lighting)
  - [Power](#power)
  - [Profiles](#profiles)
  - [Other](#other)
- [Sources](#sources)

## Tags

**Where it works:**
- **Mouse:** the setting is written to the mouse's memory; it works while the program is closed and on another
  computer.
- **Computer:** the mouse cannot do this alone. The program has to be running in the tray (K9: optional, starts off).

**Our status:**
- **Verified:** tried on the real mouse; the command and its byte layout are known.
- **Command exists, meaning unknown:** the mouse answers read commands of this family, but which byte means what has
  not been worked out.
- **Unknown:** what happens on the mouse side has never been examined.
- **Computer work:** nothing about the mouse needs to be known; the work is entirely in the program.

**Release:** `Lite` first release (1.0) · `1.x` known but after Lite · `Discovery` must first be worked out on the mouse,
last · `Out` not to be done.

## Findings and their strength of evidence

Sources: the device data and logs Synapse recorded itself on a computer where it was installed, Windows' driver list,
and the mouse's button assignments. All of them were only read; nothing was written to the mouse.

1. **Synapse does the stage switching of the top DPI button. Strong evidence, but not settled with a single press on
   the mouse.** Three independent sources say the same thing:
   - Synapse's default assignments for this mouse put the "raise DPI by one stage" job under the "app engine"
     (appEngine) heading.
   - The same event appeared five times on one day in the Synapse log: the mouse reports "Razer key 82 pressed",
     Synapse marks it as "an assignment the mouse does not support" and applies the DPI raise itself.
   - Observed earlier: with Synapse closed, the button does nothing.

   **Still open:** the mouse may have a hidden button action that changes DPI on its own. A candidate is already on
   the mouse: the top button's assignment on the second layer, action kind 6, whose meaning has not been worked out.
   A definite answer needs this action written temporarily to the first layer and pressed once. That is a discovery
   step.
2. **Synapse manages HyperShift. Weak evidence.** The only basis is that HyperShift is also under "app engine" in
   Synapse's default assignments. There is no event about it in the log. A definite answer comes from a one-press test.
3. **Synapse has calibration. Medium evidence.** Synapse's data for this mouse has a calibration section: lift-off
   distance, landing distance, asymmetric cut-off, smart tracking. Synapse sends a calibration setting to this mouse
   every time it opens. Which command that is, is not known: the `0x04` family, once taken for it, turned out to hold
   the DPI and its stages. That this data is a generic template Synapse uses for every mouse could not be ruled out.
4. **There is one report rate, not a wired and a wireless one.** This mouse does not work on a cable
   (it runs on AA batteries, through the wireless receiver or Bluetooth). The "wireless report rate" field in
   Synapse's data is a generic field Synapse keeps in every profile. What the second register that changes together
   with the report rate (`0x00/0x8E`) is, is still unknown.
5. **Synapse installs two Razer kernel drivers,** `RzCommon` and `RzDev_00b9`. They run even with Synapse closed,
   and they are attached to sub-devices of the mouse. The app works while they are present; a "get rid of Synapse
   completely" guide needed it tried without them too. Razer's own uninstaller, removing Synapse, takes 11 of the 12
   driver packages with it, and the app passed the whole hardware check through the receiver in that state. After a
   restart, with the drivers back and with every driver removed, the whole check passed through the receiver and over
   Bluetooth: the app works with and without Razer's drivers ([DISCOVERY.md](DISCOVERY.md)).
6. **The mouse's button assignments,** read before Myelin Mouse wrote any: the side buttons are volume down and volume
   up, the top button play/pause, the HyperShift button next track. So these four buttons were set to work without
   Synapse. On the second layer the top button holds action kind 6, and the HyperShift button holds HyperShift.

## Release plan

### Lite — first release

Its principle: **only what has been verified on the mouse and is stored in the mouse's own memory**, plus small jobs of
the computer (the battery in the tray, the low battery notification, and those under Other). None of it needs discovery.

| Group | Contents |
|---|---|
| Performance | DPI (a single value, or horizontal and vertical apart), DPI stages (1–5 of them, their values and the active stage), report rate |
| Buttons | 9 controls, first layer only: mouse button 1–5, keyboard key or shortcut, media key, disabled; on the HyperShift button also HyperShift, its role as shipped, so that it can be given back. Wheel directions with a warning |
| Lighting | Six ready-made effects and a color, brightness |
| Power | Battery, sleep timer, low power threshold, low battery notification |
| Other | Device information; a simple diagnostics screen showing the packets going to and from the mouse; undo all changes since the program opened; a tray icon that shows one of six things; starting with Windows; Windows' own pointer setting |

Left out on purpose:
- **Profiles** are known work but make Lite bigger; they wait for 1.x.
- **The second button layer** (HyperShift) is not offered without knowing whether it really works on the mouse.
- **Switching stages with the DPI button** is not in Lite. The user leaving Synapse must be told this plainly: in its
  default state the top button does not work without Synapse. In Lite a media key or a shortcut can be assigned to
  this button.

### 1.x — known, after Lite

1. Profiles stored on the computer (R1).
2. Turning the lighting off when the screen switches off (L4). Listening to Windows' display state is enough; there is
   nothing unknown on the mouse side.
3. Jobs the app does by listening to the mouse's buttons: switching stages with the DPI button (P5), instant
   sensitivity (P6), launching a program (B10), Windows shortcuts and typing text (B11), Boss Key (B12), per-game
   profile (R3). They all rest on one shared piece: the app being able to read the mouse's "Razer key pressed"
   messages. How to read that message has not been tried yet, so this group's first step is a small discovery:
   reading the message.

### Discovery — last

What cannot be done until its command or action kind is worked out on the mouse. The proposed order, by size of the
gain:

1. Does HyperShift work on the mouse on its own (B6). One press.
2. Does action kind 6 change DPI on the mouse (the mouse side of P5). One press.
3. Calibration (C1–C3).
4. Profiles in the mouse's own memory (R2).
5. Double click, switching profiles with a button (B7, B8).
6. Dimming the lighting when idle (L5), wave direction (L3), `0x00/0x8E` (P4).
7. Macros (B9). The most complex and least certain job.

The methods are in [PROTOCOL.md](PROTOCOL.md) (verifying a new command) and [DISCOVERY.md](DISCOVERY.md): having
Synapse change a single setting and comparing before and after, or probing with read commands only.

## Inventory

### Performance

| # | Feature | Where | Our status | Note | Release |
|---|---|---|---|---|---|
| P1 | DPI, a single value or horizontal and vertical apart | Mouse | Verified | 100–18000 | Lite |
| P2 | DPI stages (at most 5), their values and the active stage | Mouse | Verified | Synapse also offers separate horizontal and vertical values per stage, and hiding a stage | Lite |
| P3 | Report rate 125 / 500 / 1000 Hz | Mouse | Verified | Cannot be felt; verified by reading it back | Lite |
| P4 | A second register that changes with the report rate | Mouse | Command exists, meaning unknown | `0x00/0x8E` | Discovery |
| P5 | Switching stages with the DPI button | Computer (in Synapse) | Computer work; a candidate exists on the mouse | Finding 1 | 1.x / Discovery |
| P6 | Instant sensitivity: hold a button, change DPI with the wheel | Computer | Computer work | In Synapse's defaults for this mouse | 1.x |
| P7 | Sensitivity clutch: a temporary DPI while held | Most likely computer | Unknown | | 1.x |
| P8 | DPI matcher (a tool to find the speed of another mouse) | Computer | Computer work | In Synapse's module list; not verified that it is offered for this mouse | 1.x |
| P9 | Dynamic sensitivity (acceleration curve) and sensor rotation | Computer | Unknown | In Synapse's module list; not verified that it is offered for this mouse | Discovery |

### Calibration

| # | Feature | Where | Our status | Note | Release |
|---|---|---|---|---|---|
| C1 | Lift-off distance | Mouse | Unknown | No command known: the `0x04` family, once suspected, holds the DPI and its stages ([PROTOCOL.md](PROTOCOL.md#answered-but-not-understood)) | Discovery |
| C2 | Landing distance and asymmetric cut-off | Mouse | Unknown | No command known: the `0x04` family, once suspected, holds the DPI and its stages ([PROTOCOL.md](PROTOCOL.md#answered-but-not-understood)) | Discovery |
| C3 | Smart tracking / surface calibration | Mouse | Unknown | No command known: the `0x04` family, once suspected, holds the DPI and its stages ([PROTOCOL.md](PROTOCOL.md#answered-but-not-understood)) | Discovery |

### Buttons

| # | Feature | Where | Our status | Note | Release |
|---|---|---|---|---|---|
| B1 | Assigning a mouse button (1–5) | Mouse | Verified | 9 controls: 7 buttons and the wheel's 2 directions | Lite |
| B2 | Assigning a keyboard key / shortcut | Mouse | Verified | With a modifier such as Ctrl: written and read back, not yet pressed | Lite |
| B3 | Assigning a media key | Mouse | Verified | 11 codes | Lite |
| B4 | Disabling a button | Mouse | Verified | | Lite |
| B5 | Reassigning the wheel directions | Mouse | Verified | Scrolling in that direction is lost; needs a warning | Lite |
| B6 | HyperShift: a second set of buttons while one button is held | Unknown | The mouse stores both sets; reading and writing verified | Finding 2 | Discovery |
| B7 | Double click | Unknown | Action kind unknown | | Discovery |
| B8 | Switching profiles with a button | Unknown | Action kind unknown | | Discovery |
| B9 | Macro | Unknown | Unknown | Synapse has a macro recorder | Discovery |
| B10 | Launching a program | Computer | Computer work | | 1.x |
| B11 | Windows shortcuts, typing text | Computer | Computer work | Those that are keyboard shortcuts are also done on the mouse with B2 | 1.x |
| B12 | Boss Key (hide windows at once) | Computer | Computer work | Present in the assignments Synapse recorded for this mouse | 1.x |
| B13 | Controlling another Razer device | Computer | — | K2: mice only | Out |

### Lighting

| # | Feature | Where | Our status | Note | Release |
|---|---|---|---|---|---|
| L1 | Ready-made effects: off, static, breathing, spectrum, wave, reactive + color | Mouse | Verified | Written and read back ([PROTOCOL.md](PROTOCOL.md#lighting-effects)) | Lite |
| L2 | Brightness | Mouse | Verified | | Lite |
| L3 | Direction of the wave effect | Mouse | Unknown | The mouse accepts and keeps direction `0x02` too; whether the light then runs the other way was not watched | Discovery |
| L4 | Turn the lighting off when the screen switches off | Computer | Computer work | | 1.x |
| L5 | Dimming or turning off the lighting when the mouse is idle | Most likely mouse | Unknown | A separate setting in Synapse | Discovery |
| L6 | Chroma Studio / lighting synced with games | Computer | — | There is one lighting zone (the wheel) | Out |

### Power

| # | Feature | Where | Our status | Note | Release |
|---|---|---|---|---|---|
| W1 | Battery percentage | Mouse | Verified | | Lite |
| W2 | Sleep timer (1–15 minutes) | Mouse | Verified | | Lite |
| W3 | Low power threshold | Mouse | Verified | 5% by default in Synapse | Lite |
| W4 | Low battery notification | Computer | Computer work; built | Read every 5 minutes with only the tray, every minute with the window open | Lite |

### Profiles

| # | Feature | Where | Our status | Note | Release |
|---|---|---|---|---|---|
| R1 | Profiles stored on the computer: save, name, duplicate, export | Computer | Computer work | Applying a profile writes its settings to the mouse | 1.x |
| R2 | Profiles in the mouse's own memory | Mouse | Command exists, meaning unknown | `0x05` family; the Synapse log has records of writing profiles to the mouse | Discovery |
| R3 | Automatic profile by the game that opens | Computer | Computer work | | 1.x |

### Other

| # | Feature | Where | Our status | Note | Release |
|---|---|---|---|---|---|
| X1 | Device information: serial number, firmware version | Mouse | Verified | | Lite |
| X2 | Updating the mouse's firmware | — | — | Risk of breaking the mouse; needs Razer's files | Out |
| X3 | Razer account, cloud sync, usage statistics | — | — | Against the purpose of the project | Out |
| X4 | Diagnostics: packets going to and from the mouse | Computer | Computer work; built | For technical users and people adding a mouse | Lite |
| X5 | A guide to getting rid of Synapse completely: removing the drivers, then trying that the app works | Computer | Tried: the app works without the drivers | Finding 5. The guide is [LEAVING_SYNAPSE.md](LEAVING_SYNAPSE.md); it stands in the project, not in the program | Lite (as a guide) |
| X6 | Undo all changes since the program opened: every setting back to the backup taken before the first write | Computer | Computer work, on verified commands | PRODUCT.md, D3 | Lite |
| X7 | A tray icon that shows the mouse, the battery (drawn or as a number), the active stage, or two of them, with a mark when the battery is low or the mouse cannot be reached | Computer | Computer work; built | PRODUCT.md, D4 | Lite |
| X8 | A color of the user's choice for the interface | — | — | It would change nothing about the mouse (PRODUCT.md, D8) | Out |
| X9 | Starting with Windows, in the tray | Computer | Computer work; built | Needs the tray | Lite |
| X10 | Windows' "Enhance pointer precision", switched from the program | Computer | Computer work; built | With it on, the pointer goes further over Bluetooth than through the receiver at the same DPI ([DISCOVERY.md](DISCOVERY.md)) | Lite |

## Sources

- [PROTOCOL.md](PROTOCOL.md) and [DISCOVERY.md](DISCOVERY.md): verified commands, and how they were found.
- Synapse's records on a computer where it is installed (read only):
  `%LOCALAPPDATA%\Razer\RazerAppEngine\User Data\Logs\products_185_mw {…}.log`. The "Loaded deviceData" line in this
  file (device data and default assignments), the "unsupportedmapping" events (jobs Synapse does in the mouse's
  place) and the "set calibration" / "set OBM" lines were used. Product id 185, that is `0x00B9`.
- Windows driver list: `RzCommon` and `RzDev_00b9` were running while Synapse was installed.
- The mouse's button assignments: read with read commands only.
- The features said to be "in Synapse's module list" (P8, P9) were taken from the general status list in the log.
  That they are shown on this mouse's screen has not been verified; it can be confirmed by opening Synapse and
  looking.
