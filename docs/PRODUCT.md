# Product

What Myelin Mouse does, screen by screen and flow by flow. How it looks is in [`design/`](../design/README.md), how it
is built in [ARCHITECTURE.md](ARCHITECTURE.md). Every control here is tied to a row of [FEATURES.md](FEATURES.md) (the
`#` column in the tables), and the [feasibility table](#feasibility) shows what stands behind each one.

Every screen, menu, question and kind of message is drawn, with sizes, in
[`design/system/screens.html`](../design/system/screens.html). The texts here and there are the same.

## Contents

- [Decisions](#decisions)
- [Product principles](#product-principles)
- [Information architecture](#information-architecture)
- [The window](#the-window)
  - [The bar](#the-bar)
  - [The "..." menu](#the--menu)
  - [Features](#features)
  - [Keys](#keys)
  - [Explanations and reasons](#explanations-and-reasons)
- [Screens](#screens)
  - [Overview](#overview)
  - [Performance](#performance)
  - [Buttons](#buttons)
  - [Lighting](#lighting)
  - [Power](#power)
  - [Device](#device)
  - [Also on this mouse](#also-on-this-mouse)
- [The tray](#the-tray)
- [Notifications](#notifications)
- [Questions](#questions)
- [Connection states](#connection-states)
- [Writing a setting](#writing-a-setting)
- [Flows](#flows)
- [Wording](#wording)
- [Features beyond Lite](#features-beyond-lite)
- [Feasibility](#feasibility)
- [Facts about the mouse](#facts-about-the-mouse)

## Decisions

| # | Decision | Why |
|---|---|---|
| D1 | 1.x and discovery features are not shown in the interface, except one plain note on the Buttons screen (see [Features beyond Lite](#features-beyond-lite)) | A control that does nothing teaches the user to distrust every control. The roadmap belongs in the README |
| D2 | There is an overview screen, and the window opens on it (see [Overview](#overview)) | It answers "what is my mouse doing now" and does the two most frequent changes (switching the stage, switching the light off and on) without going further |
| D3 | "Undo all changes": one action, on the Device screen and in the "..." menu, puts back every setting as it was when the program first read the mouse (FEATURES, X6) | The program backs the mouse up before its first write anyway. This makes that backup reachable |
| D4 | The tray icon can show one of six things, the battery and the active stage among them (see [The tray icon](#the-tray-icon); FEATURES, X7). **Changed:** at first the active stage could also be switched from the tray menu; now that menu has only the battery, Open Myelin Mouse and Quit, and the stage is switched in the window | The DPI button does not switch stages by itself; on this mouse that job is done by software on the computer (FEATURES, finding 1). The tray was to be the nearest place to do it without opening the window. The menu is kept short instead |
| D5 | The left button cannot be remapped; it is shown locked | A mouse whose left button no longer clicks cannot be used to undo it |
| D6 | The HyperShift button is remappable, with a warning that its HyperShift role is untested and that a second layer may become reachable once it is tested (FEATURES, B6) | The mouse accepts the write and it is verified. The user may prefer a working key today |
| D7 | No comparison with Razer Synapse and no reference to it anywhere in the interface. The project's documents may say Myelin Mouse is an alternative to it. The interface names Synapse only where it is running or is looked for: the "Synapse running" state, the messages that come from it, and Device's line that says whether it runs. Both programs use the same channel to the mouse and cannot run together (a fact about the mouse, not a comparison) | Synapse can change with any update and Myelin Mouse cannot follow it |
| D8 | The accent is Razer's green, in one shade for the dark theme and a darker one for the light theme. It cannot be changed, and the theme is the one Windows has | Each color is measured against every ground it stands on, so everything stays readable. A choice would be a setting that changes nothing about the mouse |

## Product principles

1. **The mouse is the truth.** What a screen shows is what was read from the mouse, never what the program assumes.
2. **A change applies at once and is confirmed.** There is no Save button. A change is written when the user lets go
   of a control or of a key held on it, then read back. The control shows that it is writing, then that the mouse
   holds the new value.
3. **Every change can be undone.** After each change a short message offers Undo, which writes the previous value
   back. D3 undoes everything since the program opened.
4. **A change that costs something is said before it is made.** Remapping a wheel direction removes scrolling that
   way; remapping the HyperShift button gives up its role. These two ask first, and so does what would change several
   things at once: undoing everything, giving up one of two directions of the stages, and what needs the tray.
5. **Technical, but explained.** Values are shown in their real units (DPI, Hz, seconds, percent). Every concept has a
   short explanation behind the "?" beside its name (K8).
6. **Nothing runs unless switched on.** With every background feature off, closing the window closes the program (K9).
7. **One mouse at a time.** Lite works with the first supported mouse it finds.
8. **No settings window.** The few choices about the program itself are rows of the "..." menu. Language (English),
   colors, letters and keys are fixed.

## Information architecture

```
Window
├── Bar: mouse name · connection · battery ............ Refresh · Features · "..."
├── Navigation
│   ├── Overview      the mouse at a glance; switch stage, light on   W1, P2, P3, L1,
│   │                 and off; notices                                 B1, X1
│   ├── Performance   sensitivity stages, report rate                 P1, P2, P3
│   ├── Buttons       9 controls on a drawing of the mouse            B1–B5
│   ├── Lighting      effect, color, brightness                       L1, L2
│   ├── Power         battery, sleep timer, low power threshold,      W1–W4
│   │                 low battery notification
│   └── Device        identity, Razer software, undo all,             X1, X4, X5, X6
│                     diagnostics
└── Messages: write confirmations with Undo, failures

"..." menu: refresh, the tray, starting with Windows, low battery notification,      K9, W4, X6, X7
            what the tray icon shows, undo all changes, Features
Features: a window that lists everything the program does, and its keys

Tray (only when switched on): an icon (mouse, battery, stage); a menu with battery, open, quit
Windows notification (only while in the tray): low battery (when switched on)
```

The window opens on Overview, which answers "what is my mouse doing now" and does the two most frequent changes
(switching the stage, switching the light off and on) without going further. The other sections follow use: what
people change most comes first. Device is last because it is visited rarely.

## The window

- **Title.** Windows' own title bar, with everything Windows does with it (snapping, `Alt+Space`). It says `Basilisk
  V3 X HyperSpeed - Myelin Mouse` while a mouse is known, else `Myelin Mouse`.
- **Navigation.** A list at the left, always visible, with a sign and a name for each section. It is one stop of the
  Tab key and the arrows move in it, as in every list of Windows. A section this mouse has nothing for (Lighting on a
  mouse without a light) is left out; the Basilisk V3 X HyperSpeed has them all. A setting only one mouse has appears
  under ["Also on this mouse"](#also-on-this-mouse).
- **The line under the bar** says in one sentence what the screen is about.
- **The screen's name** stands only in the navigation, not as a title above the screen. A screen reader is told it
  when the screen opens: it is the name of the area that holds the screen.
- **Size.** 1080 x 760 at first and never less than 960 x 600, in units of 1/96 inch and with the title bar; both are
  cut to the work area of the monitor. At the smallest size every screen fits without scrolling sideways, with the
  longest names and values. Where the work area is narrower than that (125% on a screen 1024 wide, 150% on one 1366
  wide), the panel of the Buttons screen stands below the drawing instead of beside it. At 250 and 300% on a screen
  1920 wide Overview has one column, the effects of the light are radio buttons, and the check box for two values
  stands below its heading; at 300% the choices of the Buttons panel stand below its list.
- **Window position and size** are remembered between runs, and whether it was maximized; a place no longer on any
  monitor (one since unplugged) is not used, so the window opens centered instead.
- **Theme.** Dark or light as Windows is set, and changed with it at once. In Windows' high contrast every color is
  one of Windows' own.

### The bar

At the left the mouse: its name, how it is connected ("USB receiver", "Bluetooth"), and its battery ("Battery 41%",
"Battery unknown"; nothing for a mouse without one). When there is no mouse to speak of, one of these stands there
instead: "Looking for the mouse...", "No mouse", "Mouse asleep", "Synapse running". When it stopped answering in use,
its name stays and "Not answering" follows.

At the right three buttons, always in the same place:

| Button | Tooltip | What it does |
|---|---|---|
| Refresh | Refresh (F5) | Reads every setting from the mouse again, for when another program changed something. Gray while no mouse answers |
| ⓘ | Features (F1) | Opens and closes [Features](#features) |
| "..." | Menu | Opens the menu |

### The "..." menu

| Row | Key | What it does |
|---|---|---|
| Refresh | F5 | As in the bar |
| Keep Myelin Mouse in the tray | | Ticked while on; off at first. The master switch for everything in the background (K9). Off: closing the window ends the program |
| Start with Windows | | Ticked while on; off at first. Starts in the tray, without opening the window. Needs the tray |
| Low battery notification | | Ticked while on; off at first. The same switch as on the Power screen, where its level stands too. Needs the tray. Not there for a mouse without a battery |
| Tray icon | | Opens six rows, or two (Mouse, Active stage) for a mouse without a battery: [what the tray icon shows](#the-tray-icon). The chosen one is marked. Can be chosen while the tray is off |
| Undo all changes... | | As on the Device screen: asks first (D3) |
| Features | F1 | As in the bar |

A row that cannot be used is gray, never gone: Refresh and Undo all changes without a mouse that answers, Undo all
changes also when nothing differs. Only what tells of a battery is left out, for a mouse that has none. The rows about
the program itself work in every connection state, because they never need the mouse.

Switching on Start with Windows or Low battery notification while the tray is off asks to switch the tray on too.
Switching the tray off while one of them is on asks once and switches them off with it (see [Questions](#questions)).

### Features

A window of its own, 720 x 620, that lists everything the program does, each with one sentence: a section for each
screen, then *Every change*, *Tray*, *About* (the version, the licence, "Not affiliated with Razer.") and *Keys*,
whose last row is `F1`. `F1`, the button in the bar and the menu's row open it and close it; `Esc` closes it too. It
keeps the keyboard when the mouse is lost or comes back meanwhile.

The row of *Keep Myelin Mouse in the tray* also says how to keep the icon in sight: "Windows may put a new icon in the
hidden icons (^); drag it onto the taskbar to keep it in sight."

### Keys

| Key | What it does |
|---|---|
| `F5` | Reads every setting from the mouse again |
| `Esc` | Takes back what is being typed, or closes an explanation or a question. Never closes the program |
| `F1` | Opens and closes Features |

These are fixed, and each job has one. Everything can be done with the keyboard alone: `Tab` goes from control to
control, those of the bar too, and `Space` or `Enter` presses a button. In a field `Enter` takes what was typed, also
while `Shift` is still held. In a slider the arrows go one step, `Page Up`
and `Page Down` further, `Home` and `End` to the ends; a key held down moves the value, and it is written once, when
the key comes up. A list is one stop of `Tab`, and the arrows move in it. In the list of screens, on the labels of the
mouse and in the rows of Diagnostics an arrow chooses at once. As soon as one choice of a list is written to the mouse,
an arrow only moves in that whole list and `Space` or `Enter` chooses, so that passing over a choice writes nothing.

### Explanations and reasons

- **The bar's buttons have a tooltip,** gray ones too: the name and its key, half a second after the pointer rests
  there, for five seconds.
- **"?" stands beside every concept** that needs a word (see [Concept explanations](#concept-explanations)). Its text
  shows when the pointer rests on "?" for a moment or "?" has the keyboard, and stays while the pointer is on "?" or
  on the text itself, or the keyboard on "?". `Esc` or a press on the text closes it: it may lie over what somebody
  wants.
- **Why something is gray, and which values are allowed,** stands beside the control in words, never only in a
  tooltip.

## Screens

Each table lists every control: the FEATURES row it rests on, its values, when it is written, and how it is undone.
"Undo" in the last column means the message's Undo, which writes the previous value back.

### Overview

*Your mouse as it is right now.* · [Drawn](../design/system/screens.html#screen=overview)

Two columns: This mouse and Buttons at the left, Sensitivity and Lighting at the right, Background below them. In a
narrow window one: This mouse, Sensitivity, Lighting, Buttons. Notices stand above everything else, only when there are
any.

| Part | # | What it shows | What it changes | Undo |
|---|---|---|---|---|
| This mouse | X1, W1, W2 | Drawing, name, connection, battery, sleep timer. Links to Device | — | — |
| Sensitivity | P2, P3 | The active stage and its DPI; a button per stage; the report rate. Links to Performance | Choosing a stage makes it active (written at once, as on Performance) | Undo |
| Lighting | L1, L2 | The effect the mouse holds, its color, the brightness. Links to Lighting | "Light off" writes the off effect; it then reads "Light on", which writes back the last effect other than off that Myelin Mouse saw on the mouse. Without one, "Light on" is not offered | Undo |
| Buttons | B1–B5 | Only the controls not doing their [usual job](#buttons), each with its action in words; else "Every control does its usual job." Links to Buttons | — | — |
| Background | K9 | Whether closing the window ends Myelin Mouse or leaves it in the tray, which background features are on, and where to change it: "Change this in the menu behind the three dots." | — | — |
| Notices | — | Only when there is something: the last write failed (until a later one goes well); the DPI is not the active stage's; a button holds an action set by other software. Each with its action or link | — | — |

The Overview's parts fill in as their reads arrive, so the screen is usable before every value is in. A value not read
is "Unknown".

### Performance

*Changes are written to the mouse when you let go, and read back.* ·
[Drawn](../design/system/screens.html#screen=performance)

| Control | # | Values | Written | Undo |
|---|---|---|---|---|
| Stage value | P2 | 100–18000 DPI. The slider moves in steps of 50, with as much room for 100 to 400 as for 4500 to 18000; the number box takes any whole number, and one outside the range becomes the nearest end | On release of the slider, on Enter or leaving the number box | Undo |
| Separate horizontal and vertical | P1, P2 | Off: one value per stage. On: each stage shows a horizontal (H) and a vertical (V) value. On by itself when the mouse holds different ones, and then on until it is switched off | Turning it on writes nothing. Turning it off while values differ asks which axis to keep, then writes | Undo |
| Active stage | P2 | One of the stages; the active one is marked and says "active" | On choosing | Undo |
| Add stage | P2 | Up to 5 stages; the new stage copies the value of the last one | On adding | Undo |
| Remove stage | P2 | At least 1 stage stays. Removing the active stage makes the one before it active | On removing | Undo |
| Report rate | P3 | 125, 500, 1000 Hz, with "every 8 ms", "every 2 ms", "every 1 ms" | On choosing | Undo |
| Enhance pointer precision | — | Off, on: Windows' own setting, for every mouse on the computer. Nothing is written to the mouse | On switching | The switch |

**One model of sensitivity.** The mouse keeps a current DPI (P1) apart from its stages (P2). The screen shows only the
stages, and the current DPI is always the active stage's value: every change of the stages also writes the current
DPI, as the active stage's value, and reads it back. If the mouse is read at a DPI that is not its active stage's
value (another program set it, or the mouse took a change only in part), the screen says so above the stages and offers
to "Use stage N" or "Add it as a stage" (not at five stages, and not when another stage has that value already).

**The pointer in Windows.** With "Enhance pointer precision" on, Windows moves the pointer further for the same DPI
over Bluetooth, whose reports are fewer and larger. While the mouse is on Bluetooth and the setting is on, a note
above the stages says so and offers "Turn it off". The switch at the end of the screen shows the setting as Windows
has it (read again when the window gets the focus) and changes it both ways, on any connection. Myelin Mouse never
changes it by itself.

**What is not offered:** the DPI button switching stages (P5, 1.x), hiding a stage (the mouse has no known way),
reordering stages by dragging (the write can do it; it is left for after Lite).

### Buttons

*What each control does. Stored in the mouse, so it works without Myelin Mouse running.* ·
[Drawn](../design/system/screens.html#screen=buttons)

At the left a drawing of the mouse, seen from above. Around it a label for each control, with its name and what it
does now, and a line that ends on the control itself. At the right the panel of the chosen control.

The labels are the list of controls: `Tab` comes to it once, the arrows go from label to label and choose at once, as
in the list of screens, and a click on the drawing does the same, so the drawing and the list are one. Up and down go
through the left column and then the right one, left and right to the nearest label across. A control not doing its
usual job is drawn with a dashed outline. The usual jobs are left, right and middle click, back, forward, scrolling
and HyperShift, each on its own control; the top button has none, so whatever it does counts as changed. An action set
by other software is written in the color of a caution and says so in words.

**The panel** says where the control is ("Behind the wheel.") and what it does ("Now: Play / pause"). Below that
stands the list of kinds of action. Choosing a kind shows its choices, marked with what the mouse holds; nothing is
written until one is chosen (a mouse button, a media code, "Use this key" after recording one, "Set it to do
nothing"). "Scroll" and "HyperShift" have no further choice and are written as soon as they are chosen. So in the
whole list of kinds an arrow only moves, and `Space` or `Enter` chooses.

| Control | # | Choices | Written | Undo |
|---|---|---|---|---|
| Left button (`0x01`) | B1 | Locked to left click (D5). It can be chosen like the others, and its panel says why it is locked | — | — |
| Right, wheel click, two thumb buttons, top button (`0x02`, `0x03`, `0x04`, `0x05`, `0x60`) | B1–B4 | Mouse button: left, right, middle, back, forward (1–5). Keyboard key or shortcut. Media and apps (the eleven verified codes). Nothing | On choosing | Undo |
| HyperShift button (`0x39`) | B1–B4, B6 | As above, plus "HyperShift" (its current role). Leaving HyperShift asks first (D6) | After the question | Undo |
| Wheel up, wheel down (`0x09`, `0x0A`) | B5 | "Scroll" (the default), and everything above. Leaving "Scroll" asks first | After the question | Undo, or choose "Scroll" again |

**Keyboard key or shortcut.** A field that records the next key pressed, with the modifiers held (Ctrl, Shift, Alt,
Win). It takes every key but Tab, which moves on; `F1`, `F5` and `Esc` are recorded too while the keyboard is in it.
The key's place on the keyboard is recorded, so a shortcut stays the same key whatever the layout, and it is named in
the layout Windows uses. A modifier alone is refused, because the mouse would send nothing useful; it stays in the
field, so that one of "Other keys" can join it, but what was recorded before comes back when it is let go. `Alt+F4`
and the keys Windows keeps for itself, such as `Win+L`, cannot be recorded, and the text below the field says so.
"Other keys" lists those without a letter of their own (Print Screen, Scroll Lock, Pause, Insert, Menu, F13–F24); one
chosen there keeps the modifiers recorded. A shortcut is written `Ctrl+Shift+C`: Ctrl, Shift, Alt, Win, then the key.
The right Alt key, `AltGr` on many keyboards, types other characters than the left one, so it is recorded as itself
and written "Right Alt". Keys that type nothing have a name in words ("Right arrow", "Page Up", "Num 1").

**Media and apps.** Play/pause, next track, previous track, stop, volume up, volume down, mute, mail, browser home,
calculator, search. The one that is chosen, pointed at or has the keyboard is described by what Windows does with it,
not only by its name: "Opens the app Windows uses for e-mail, which may be your browser." Below it: "Windows decides
what opens."

**An action the program does not know** (one set by other software, such as the top button's second-layer entry) is
shown as "Set by other software" with its raw bytes in a detail line. It is kept as it is unless the user chooses
something else, and the screen says that it cannot be recreated once replaced.

**What is not offered:** the second layer (HyperShift, B6), double click (B7), profile switching (B8), macros (B9),
launching programs and other computer-side actions (B10–B12). See [Features beyond Lite](#features-beyond-lite).

### Lighting

*The wheel light.* · [Drawn](../design/system/screens.html#screen=lighting)

The name of the light comes from the mouse's file.

| Control | # | Values | Written | Undo |
|---|---|---|---|---|
| Effect | L1 | Off, static, breathing, spectrum, wave, reactive. A small drawing of the wheel beside them shows the light | On choosing | Undo |
| Color | L1 | Static, breathing and reactive only. Any color; a row of ten presets, named; a hex field (`#44D62C`, `44d62c` or `#4d2`; anything else writes nothing); a hue slider that keeps the color's saturation and brightness (a gray gets full saturation, a very dark color full brightness) | On a preset, on release of the hue slider, on Enter or leaving the hex field | Undo |
| Speed | L1 | Reactive only: 1–4 | On choosing | Undo |
| Brightness | L2 | 0–100% (the mouse stores 0–255) | On release, or on Enter | Undo |

**An effect Myelin Mouse does not offer,** set by other software (the wave in the other direction, breathing in two
colors), is marked as none of the six, and the screen says "Set by other software. Myelin Mouse keeps it as it is, but
can't recreate it once you replace it." Undo and Undo all changes still put it back byte for byte. The wave effect has
one direction and one speed, the only ones seen working (L3 is a discovery item), so it has no options.

**What Myelin Mouse remembers,** per mouse and between runs, as the mouse holds one effect only: the last effect other
than off (what "Light on" writes back), the color last used with each effect, and the reactive speed. Choosing an
effect writes it with the color last used with it, else the color on screen, else Razer's green; reactive starts at
speed 3 until another is chosen.

### Power

*Battery and sleep. The mouse keeps these itself.* · [Drawn](../design/system/screens.html#screen=power)

The sentence names only what the mouse has: without a battery it is "Sleep. The mouse keeps this itself.", with nothing
but a battery "The battery of the mouse."

| Control | # | Values | Written | Undo |
|---|---|---|---|---|
| Battery | W1 | 0–100%, read only, with "Read 2 minutes ago"; at or below the warning level a caution sign and "Low" beside it. Read on opening, on refresh, and every minute while the window is open. Right after the mouse wakes it reports full until it has measured it; that is read again, not shown | — | — |
| Sleep after | W2 | 1–15 minutes in steps of 30 seconds (the mouse stores 60–900 seconds). A value read that is not on a step is shown exactly: "now 4 min 50 s" under the name | On release, or on Enter | Undo |
| Low power mode from | W3 | 1–100%. The mouse accepts 0–255 raw; 0 would never trigger, so it is not offered | On release, or on Enter | Undo |
| Low battery notification | W4 | Off by default. On: one Windows notification when the battery falls to the chosen level (10–50%, default 15%), and one more at 5%; after charging above the level, it comes again the next time | On switching: kept by the program, not the mouse. The level is taken on Enter or when its box is left; anything outside 10 to 50 goes back | Switch it back |

The low battery notification needs the program to run in the tray. While the tray is off the screen says so, and
switching the notification on asks to switch the tray on too. Its switch is also a row of the "..." menu; the two are
always the same.

### Device

*What the mouse says about itself, and what Myelin Mouse has done.* ·
[Drawn](../design/system/screens.html#screen=device)

| Control | # | Values | Written | Undo |
|---|---|---|---|---|
| This mouse | X1 | Name, vendor and product id, serial number, firmware, connection, device mode. "Copy all" copies them and the program's version as text for bug reports, and says "Copied" | — | — |
| Razer software | X5 | That Razer Synapse is not running; while it is, [its state](#connection-states) stands in place of this screen, as Myelin Mouse cannot share the mouse with it. Which Razer drivers are in use, by their Windows names (running now; a removed driver leaves a stopped service entry behind, which does not count), or "None". Plain information, no advice: the guide to removing them (X5, [LEAVING_SYNAPSE.md](LEAVING_SYNAPSE.md)) is linked from here once the project has a published address | — | — |
| Undo all changes | X6 (D3) | Every setting back to the backup taken before the first write since the program opened, the lighting effect included | Asks first, then writes each setting that differs and reads it back | — |
| Diagnostics | X4 | Closed at first. The last 200 exchanges with the mouse: time, what it was, status, the bytes sent. Copy as text, clear | — | — |

**Undo all changes** says when it goes back to and how much has changed: "Puts every setting back to how it was at
14:02. 3 settings have changed since." It is gray, here and in the menu, when there is nothing to put back: "Myelin
Mouse has not changed this mouse since it opened." or "Every setting is as it was at 14:02." Its question lists each
change as "setting: now → then", and one message reports the whole, on whichever screen is open.

**Diagnostics** shows the newest exchange first, and new ones as they happen. "What" names the verified commands
("sleep timer · set") and shows any other by its id. The chosen row shows every byte sent and received directly below
it, inside the list, so that they are in sight however long the list is. The copied text has them all. While the list is
empty, Copy and Clear are gray and "No exchanges yet." stands there.

A development build adds a "Development" section with the fault switch (section 7 of ARCHITECTURE.md).

### Also on this mouse

A setting only one mouse has, described in its file, appears on the screen its name belongs to, else on Device, under
the heading "Also on this mouse" (ARCHITECTURE.md, section 1). It is one of five kinds: a slider with a number box, a
row of choices, a percentage, a check box, or a value to read. The Basilisk V3 X HyperSpeed has none.

## The tray

Present only while "Keep Myelin Mouse in the tray" is on.

- **Tooltip:** "Myelin Mouse · Battery 41% · Stage 3, 1600 DPI". When the mouse cannot be reached, it says why
  instead, in the words of the bar ("Myelin Mouse · Mouse asleep").
- **Clicks:** left click opens the window, or brings it to the front. Right click opens the menu. Middle click does
  nothing.
- **Menu:**
  - Battery 41% (gray, to be read). When the mouse cannot be reached, it says why instead. A mouse without a battery has
    no such row
  - Open Myelin Mouse
  - Quit

### The tray icon

The icon is the part of Myelin Mouse that is on screen all day, so the user chooses what it shows: "..." menu, Tray
icon. While the tray is on, the icon changes as soon as another row is chosen.

| Choice | The icon | Notes |
|---|---|---|
| Mouse (default) | A plain drawing of a mouse | Myelin Mouse's own drawing, not Razer's |
| Battery | A battery whose fill follows the level | Readable at 16 px |
| Battery number | The percentage as digits, "41" | Two digits fit at 16 px, drawn on whole pixels and most of the icon high; at 100% the full battery drawing is shown instead of three digits |
| Mouse and battery | The mouse with a battery bar beside it | |
| Active stage | The stage number, 1–5 | The quickest way to see which stage is active, since the mouse itself does not show it |
| Stage and battery | The stage number with a battery bar beside it | |

**Color.** White on a dark taskbar, black on a light one, as Windows' own icons; it follows Windows' theme as it
changes. In high contrast it has that mode's two colors and nothing is drawn fainter, because that would be a third:
the mark says that the mouse is not reached, and the hollow shape of everything but a number.

**Marks,** in the corner, on top of whatever the icon shows:

| Mark | When |
|---|---|
| Low battery: an exclamation mark on amber | The battery is at or below the warning level (the low battery notification's level, 15% by default), also while the notification is off |
| Not reachable: a dash on gray | The mouse is still being looked for, asleep, not found or not answering, or Synapse is running. The mouse and the batteries are also drawn hollow, and the whole icon fainter (not in high contrast) |

Each mark has its own sign, so its color is never the only thing that tells it.

**Not read yet.** What is not known is left out: the bar beside the mouse or the stage, and the mark. When nothing is left,
the plain mouse stands there.

**No animation.** A blinking or pulsing icon costs processor time all day and draws the eye for nothing; the mark
carries urgency instead.

**How often it changes.** The battery and the active stage are read every 5 minutes while only the tray is on (the
same read the low battery notification uses), at once after any change Myelin Mouse makes, and when the mouse wakes.

**Drawn, not scaled.** Windows asks for 16, 20, 24 and 32 pixel icons depending on the display's scaling. Each size is
drawn for its own grid, so the digits and the battery stay sharp rather than blurred by scaling.

**Started with Windows while the tray is off.** An entry can be left from before, when the settings were changed by
hand. Then the program takes the entry away and ends at once: without a window and without an icon nobody would find
it.

## Notifications

Inside the window, two kinds of message:

- **A confirmation,** "Stage 3 set to 1800 DPI", with **Undo**. It is a card over the lower right corner of the screen
  for 3 seconds, and nothing moves when it comes and goes. A green line at its lower edge grows shorter with the time
  that is left. While the pointer or the keyboard is on the card, time and line stand still; then they go on from
  there. Where Windows is told to show no animations there is no line. When the pointer or the keyboard is at work in
  that corner as it comes, or within two rows of a list of it, it stands in the lower left one: so it does not cover
  what is pressed next. There is one at a time: a new one replaces it, with all of its time. It goes with its window: a window opened again from the tray shows
  failures, but no confirmation from before. Undo writes the previous value back and confirms it in the same way; the
  keyboard then goes to the control that was changed.
- **A failure** has a row of its own below the line under the bar, pushes the screen down, and stays until it is closed
  or settled by the next message about the same setting: a new failure stands in its place, a confirmation takes it
  away. A confirmation about another setting never does. Undo all changes takes away the failures of every setting that
  is back. A failure also takes away the confirmation about the same setting. The sensitivity stages are one setting.
  It names what failed and why, in words ("The mouse stopped answering; it may be asleep. Move it, then try again."),
  with **Try again** where that can help. The control shows the value the mouse really holds again, read back from the
  mouse. What Bluetooth made the mouse lose stands in such a row too, whether or not it could be put back.

Every message has a close button. For the keyboard it comes just before the screen. A screen reader hears a failure at
once and a confirmation when it has finished speaking.

One Windows notification stands outside the window: the low battery one, when switched on, and only while Myelin Mouse
is in the tray.

## Questions

A question is Windows' own dialog, so it looks and is used like any other of Windows, and it is light in the dark
theme too. It starts on Cancel, its buttons say what they do, and `Esc` or closing it changes nothing. Nothing else
can be used until it is answered; then the keyboard goes back to where it was.

| Question | When | Buttons |
|---|---|---|
| Stop scrolling up? / Stop scrolling down? | A wheel direction gets another action than Scroll | Remap Wheel up / Remap Wheel down, Cancel |
| Replace HyperShift? | The HyperShift button gets another action (D6) | Replace, Cancel |
| Use one sensitivity for both directions? | "Separate horizontal and vertical" is switched off while values differ | Keep horizontal, Keep vertical, Cancel |
| Keep Myelin Mouse in the tray? | Something that needs the tray is switched on while the tray is off | Keep in tray, Cancel |
| Switch off what needs the tray? | The tray is switched off while something that needs it is on | Switch them off, Cancel |
| Undo all changes? | Undo all changes, from Device or from the menu | Undo all changes, Cancel |

## Connection states

These replace the screen. The bar, its menu and the navigation stay, so what is about the program itself is always
reachable.

| State | When | What the user sees | What happens next |
|---|---|---|---|
| Looking | On start, until the first answer | "Reading the mouse...", and the outlines of a screen without values | Moves to one of the states below |
| Ready | The mouse answered | The screens | — |
| No mouse | No supported mouse is attached | "No supported mouse found", what to do, and the list of supported mice | Windows tells when one arrives; it is then read at once |
| Asleep | The receiver answers but the mouse does not (status `0x04`), or a mouse paired over Bluetooth does not answer | "The mouse isn't answering", and how to wake it | Checks again every 2 seconds |
| Synapse running | Razer Synapse is running | What to do, and below it, quieter, why Myelin Mouse waits | Nothing is sent to the mouse until Synapse is gone. Checks again every 2 seconds |
| Lost | The mouse stopped answering during use | The screens stay, dimmed and not to be used, with a row above them that says so and that the values are the last ones read | Checks again every 2 seconds; when it answers, everything is read again |

With only the tray on, the checks come every 10 seconds instead of every 2.

**Over Bluetooth** ([fact 4](#facts-about-the-mouse)). Myelin Mouse looks for the mouse through its receiver first,
then over Bluetooth, where it uses Razer's own Bluetooth service. The states above are the same; the bar, Overview and
Device name the connection "Bluetooth". Bluetooth reaches every setting the receiver does but one: the stages, the
current DPI, the buttons, the lighting effect and its color, the brightness, the sleep timer, the low power level, the
battery and the mouse's identity, firmware version included. The report rate is the receiver's alone: over Bluetooth
the mouse reports about 115 times a second whatever it is set to, a pace the Bluetooth link sets, and no command on
that channel reads or writes it. It stays on screen, gray, with "Only through the receiver. The mouse is on Bluetooth,
which doesn't reach this setting.", and Overview gives the rate as "only through the receiver".

A mouse asleep on Bluetooth drops its connection: in use, the screens stay dimmed with "The mouse stopped answering",
as through the receiver, and the program finds it again soon after it moves; found asleep on start, it reads as
asleep. A mouse that falls asleep on Bluetooth while it is still storing a change wakes with some of its settings at
the factory's (PROTOCOL.md): when the program finds it again, it writes back every setting it held before, and says by
name which it put back, or could not. Which stage is active is left as the mouse says, since its DPI button may have
woken it. The pointer moves further for the same DPI over Bluetooth when Windows' "Enhance pointer precision" is on
(fewer, larger reports): Performance says so and offers to turn it off.

## Writing a setting

The same for every control:

1. **Idle:** the value the mouse holds.
2. **Writing:** the control shows the new value with a quiet "writing..." beside it; it stays usable. Changes to the
   same control while a write is in flight are merged into one: only the last value is written. Writes go to the mouse
   one at a time.
3. **Confirmed:** the value is read back and matches. The word disappears and the message with Undo appears.
4. **Failed:** the value is read back from the mouse and shown as it really is; the failure message appears.

Choosing what the mouse already holds writes nothing.

## Flows

**First launch**
1. The window opens on Overview in the Looking state.
2. Myelin Mouse looks for Synapse, then for the mouse.
3. Ready: the screens fill with the values read. Nothing is written.
4. Every background feature is off; nothing asks about them.

**Changing sensitivity**
1. The user drags stage 3's slider to 1800 and lets go.
2. Stage 3 shows "writing..."; the stages and the current DPI (the active stage's value) are written and read back.
3. Confirmed: "Stage 3 set to 1800 DPI", with Undo.

**Adding and removing a stage**
1. "Add stage" appends stage 5 with the last stage's value; the stages are written. At five the button is gray, and
   beside it stands "5 of 5. A mouse holds up to 5 stages."
2. "Remove" on the active stage makes the stage before it active; the stages are written. With one stage left, Remove
   is gray, and the line below says "1 of 5. A mouse needs at least one stage."

**Remapping a wheel direction**
1. The user chooses "Wheel down", then "Keyboard key or shortcut", presses Page Down, then "Use this key".
2. The question "Stop scrolling down?" names the new action and what is lost.
3. On confirming: written, read back, confirmed, with Undo.

**Remapping the HyperShift button** (D6)
1. The user chooses a new action for the HyperShift button.
2. The question "Replace HyperShift?" says that the button's role is not tried yet and what it may become.

**Choosing a lighting effect**
1. The user chooses Breathing. The colors appear, with the one last used for breathing (or a default).
2. The effect is written and read back; "Breathing" is marked, and the message offers Undo.

**A write fails**
1. The control goes back to the value read back from the mouse.
2. The failure message says why and offers Try again. Overview tells it too, until a later write goes well.
3. If the mouse stopped answering, the window moves to the Lost state.

**Undo all changes** (D3)
1. Device or the "..." menu → Undo all changes. The question lists the settings that will change, from what to what.
2. Each setting is written and read back, one at a time.
3. One message: "Every setting is back as it was at 14:02", or what could not be put back and why. The messages about
   earlier failed changes go, except those about a setting that could not be put back.

**Switching the light off and on from Overview**
1. "Light off" writes the off effect; the button becomes "Light on".
2. "Light on" writes back the effect and color from before; the button becomes "Light off" again.

**Synapse is running**
1. On start, or when Synapse starts while Myelin Mouse is open, the Synapse running state replaces the screen.
2. When Synapse closes, Myelin Mouse reads the mouse again and continues.

**Closing the window**
1. Tray off: the program ends. Nothing keeps running.
2. Tray on: the window hides; the tray icon stays. "Quit" in the tray menu ends the program.
3. A change already made is still written before the program ends.

**Switching background features on**
1. "..." menu or Power → Low battery notification, while the tray is off.
2. The question "Keep Myelin Mouse in the tray?". "Keep in tray" switches both on, Cancel neither.

## Wording

The interface is in English only. Labels use sentence case; explanations are one or two short sentences. A message
names the thing and what happened, without "please", "error" or "successfully" and without an exclamation mark. `...`
ends what goes on or asks more; `…` stands only where something was cut. Quotes and apostrophes are straight.

A value is written the same way everywhere: "41%", "1600 DPI", "800 × 400 DPI", "500 Hz", "4 min 50 s", "Static,
#44D62C", "Reactive, #44D62C, speed 3", "Ctrl+Shift+C".

### Concept explanations

Shown by the "?" beside the name. Those of the Buttons screen stand in the panel instead, when their kind is chosen.

| Concept | Explanation |
|---|---|
| Sensitivity stages | Up to five saved sensitivities. One is active at a time. DPI is how far the pointer moves for each inch the mouse moves; higher is faster. |
| Sensitivity (Overview) | Up to five saved sensitivities. One is active at a time. Choosing one here makes it active on the mouse at once. |
| Separate horizontal and vertical | Lets sideways and up-down movement have different sensitivities. |
| Report rate | How many times a second the mouse tells the computer where it is. Higher uses a little more battery. |
| Lighting, Effect | What the wheel light does. The mouse keeps it, so it goes on when Myelin Mouse is closed. |
| Speed | The light lights up when a button is pressed, then fades. Speed sets how fast it fades. |
| Brightness | How bright the wheel light is. 0% is off. |
| Sleep after | How long the mouse waits without moving before it sleeps to save battery. Any movement or click wakes it. |
| Low power mode from | Below this battery level the mouse switches to its low power mode. |
| Low battery notification | A Windows notification when the battery gets low. Needs Myelin Mouse to stay in the tray. |
| Undo all changes | Puts back every setting as it was before Myelin Mouse first changed the mouse since it opened. |
| Diagnostics | Every message sent to the mouse and its answer. Useful for bug reports and for adding a new mouse. |
| Scroll (panel) | The wheel's normal job. Anything else replaces scrolling {up/down}. |
| Media and apps (panel) | Keys that control playback or open apps. / Windows decides what opens. |
| Nothing (panel) | The control does nothing when pressed. For a wheel direction also: Rolling the wheel this way will no longer scroll. |
| HyperShift (panel) | A button that, while held, can give the other buttons a second set of actions. It is this button's role when the mouse ships. Whether it works with Myelin Mouse isn't known yet. |

### Section and control labels

| Where | Text |
|---|---|
| Navigation | Overview · Performance · Buttons · Lighting · Power · Device |
| Bar | Refresh · Features · Menu · USB receiver · Bluetooth · Battery {n}% · Battery unknown · Looking for the mouse... · No mouse · Mouse asleep · Synapse running · Not answering |
| "..." menu | Refresh · Keep Myelin Mouse in the tray · Start with Windows · Low battery notification · Tray icon · Undo all changes... · Features |
| Tray icon | Mouse · Battery · Battery number · Mouse and battery · Active stage · Stage and battery |
| Overview | This mouse · Connection · Battery · Sleeps after · Buttons · Sensitivity · Stage {n}, {dpi} DPI · Report rate {n} Hz · Lighting · Brightness {n}% · Light off · Light on · Background · Unknown |
| Performance | Sensitivity stages · Separate horizontal and vertical · H · V · Stage {n} · active · Add stage · Remove stage {n} · {n} of 5 · Report rate · Pointer in Windows · Enhance pointer precision |
| Buttons | Left button · Right button · Wheel click · Wheel up · Wheel down · Thumb button, front · Thumb button, back · Top button · HyperShift button · Now: {action} · Mouse button · Keyboard key or shortcut · Media and apps · Nothing · Scroll · HyperShift · Press a key... · Other keys · Use this key · Set it to do nothing · Set by other software · Bytes: {bytes} |
| Where a control is | Press the wheel down. · Rolling the wheel away from you. · Rolling the wheel towards you. · Behind the wheel. · On the left side, in front of the thumb buttons. · Under your thumb, at the front. · Under your thumb, at the back. |
| Mouse buttons | Left click · Right click · Middle click · Back · Forward |
| Lighting | Effect · Off · Static · Breathing · Spectrum · Wave · Reactive · Color · Speed · Brightness |
| Colors | Green · White · Red · Orange · Yellow · Teal · Blue · Indigo · Purple · Pink |
| Power | Battery · Low · Read {when} · Sleep · Sleep after · Low power mode from · Notification · Low battery notification · Notify me at · You'll get a second one at 5%. |
| Device | This mouse · Model · Ids · Serial number · Firmware · Connection · Mode · Normal · Driver · Copy all · Copied · Razer software · Razer Synapse · Not running · Drivers in use · None · Undo all changes... · Diagnostics · Time · What · Status · Sent · Received · Copy · Clear |
| Tray menu | Battery {n}%, or why the mouse is not reached · Open Myelin Mouse · Quit |

Media and apps, each with what is said about it:

| Name | Text |
|---|---|
| Play / pause | Pauses or resumes whatever is playing. |
| Next track | Skips to the next track in the player Windows is controlling. |
| Previous track | Goes back a track. |
| Stop | Stops playback. |
| Volume up | Raises the system volume. |
| Volume down | Lowers the system volume. |
| Mute | Mutes or unmutes the system volume. |
| Mail | Opens the app Windows uses for e-mail, which may be your browser. |
| Browser home | Opens your browser at its home page. |
| Calculator | Opens the Windows calculator. |
| Search | Opens Windows search. |

### Messages

| Situation | Text |
|---|---|
| Change confirmed | "{Setting} set to {value}" · Undo |
| Stages changed | "Stage {n} set to {dpi} DPI", "Stage {n} is active, {dpi} DPI", "Stage {n} added, {dpi} DPI", "Stage {n} removed"; several at once: "Sensitivity stages changed" · Undo |
| Undo came too late | "Couldn't put back {setting}. Myelin Mouse no longer remembers the value from before." |
| Undo confirmed | "{Setting} back to {value}", "Stage {n} back to {dpi} DPI", "Sensitivity stages put back" |
| Write failed, mouse asleep | "Couldn't change {setting}. The mouse stopped answering; it may be asleep. Move it, then try again." · Try again |
| Write failed, value refused | "Couldn't change {setting}. The mouse refused {value}." · Try again |
| Value outside what the mouse takes (not sent) | "Couldn't change {setting}. The mouse doesn't take {value}." |
| Write failed, taken in part | "Couldn't change {setting}. The mouse was busy and took only part of the change." · Try again. Only when the mouse answered busy to the end and yet holds {value}: the stages, but not the DPI that goes with them |
| Write failed, no backup | "Couldn't change {setting}. Couldn't save a backup, so nothing was changed." · Try again |
| Write failed, Synapse | "Couldn't change {setting}. Razer Synapse is running, so nothing was sent to the mouse. Close Synapse, then try again." · Try again |
| Read back differs | "Couldn't change {setting}. The mouse holds {actual} instead of {wanted}. It may not support that value." When only the active stage differs, it is named: "The mouse holds Stage 2, 800 DPI instead of Stage 1, 400 DPI." |
| No mouse | "No supported mouse found" / "Plug in the receiver, or switch the mouse on." / "Myelin Mouse notices when it is there." / Supported mice |
| Asleep | "The mouse isn't answering" / "Move it or press a button to wake it." / "Checking again every 2 seconds." |
| Lost | "The mouse stopped answering. Checking again every 2 seconds; the values below are the last ones read." |
| Synapse running | "Razer Synapse is running" / "Myelin Mouse and Synapse use the same channel to the mouse, and their messages mix. Close Synapse, including its tray icon, and Myelin Mouse carries on." Below it, quieter: "Why Myelin Mouse waits: it ignores an answer meant for Synapse, but Synapse could take one of its answers for its own and write that wrong value back to the mouse, which keeps it after both programs close. So while Synapse runs, Myelin Mouse sends the mouse nothing." / "Checking again every 2 seconds." |
| DPI not a stage | "The mouse is set to {dpi} DPI, which isn't one of its stages." · Use stage {n} · Add it as a stage |
| DPI of another stage | "The mouse is set to {dpi} DPI, but stage {n} is active." · Use stage {n} |
| Pointer faster over Bluetooth | "Over Bluetooth the pointer now moves faster than through the receiver. The mouse's DPI is the same; Windows' "Enhance pointer precision" speeds up Bluetooth's fewer, larger movements more." · Turn it off |
| Under Enhance pointer precision | "A setting of Windows, for every mouse on this computer: the faster you move the mouse, the further the pointer goes for the same distance. When it is off, the pointer moves the same over Bluetooth and through the receiver." |
| Pointer precision changed | "Enhance pointer precision is off in Windows" / "Enhance pointer precision is on in Windows" |
| Windows refuses it | "Couldn't change Enhance pointer precision. Windows didn't take the change. You can change it in Windows' mouse settings, under Pointer Options." |
| Another level typed at "Notify me at" | "Choose a level from 10% to 50%." The box goes back to what it had |
| Windows refuses the clipboard | "Couldn't copy. Another program is using the clipboard." |
| Beside the report rate | "The difference is hard to feel. The rate shown is read back from the mouse." |
| Not reached over Bluetooth | "Only through the receiver. The mouse is on Bluetooth, which doesn't reach this setting." |
| Stage limit | "{n} of 5. A mouse holds up to 5 stages." |
| Last stage | "1 of 5. A mouse needs at least one stage." |
| Unknown action or effect | "Set by other software. Myelin Mouse keeps it as it is, but can't recreate it once you replace it." |
| Left button locked | "The left button can't be changed, so the mouse always has a way to click." |
| Recorder | "Press the key or shortcut now. Tab moves on. Alt+F4 and keys Windows keeps, such as Win+L, can't be recorded." |
| Modifier alone | "Add a key to {modifier}. A modifier on its own does nothing." |
| Key the mouse can't send | "The mouse can't send this key." The field keeps what it had |
| Control not read | "Unknown" on its label, and in the panel "What this control does wasn't read. Refresh (F5) reads it again." beside the gray kinds |
| Wheel question | "Stop scrolling {up/down}?" / "Wheel {up/down} will do "{action}" instead of scrolling {up/down}. Scrolling {up/down} stops working until you set it back to Scroll." For Nothing: "Wheel {up/down} will do nothing instead of scrolling {up/down}. ..." |
| HyperShift question | "Replace HyperShift?" / "This button is set to HyperShift. Whether HyperShift works with Myelin Mouse isn't known yet; if it does, a second set of button actions becomes usable." |
| One axis question | "Use one sensitivity for both directions?" / "Some stages have different horizontal and vertical values. Which should every stage keep?" |
| Tray needed | "Keep Myelin Mouse in the tray?" / "{Feature} needs Myelin Mouse to stay in the tray after you close the window." |
| Tray switched off | "Switch off what needs the tray?" / "Low battery notification and Start with Windows need Myelin Mouse in the tray, so they switch off with it."; with one of them: "{Feature} needs Myelin Mouse in the tray, so it switches off with it." |
| Undo all question | "Undo all changes?" / "Puts {n} settings back to how they were at {time}.", with one: "Puts 1 setting back to how it was at {time}." / a line for each: "{Setting}: {now} → {then}". When only the active stage differs, it is named: "Sensitivity stages: Stage 2, 800 DPI → Stage 1, 400 DPI" |
| Undo all done | "Every setting is back as it was at {time}" |
| Undo all, not everything put back | "Couldn't put back {settings}." and the reason, as for a failed write. With two reasons one message has a sentence for each: "Couldn't put back the report rate and the wheel light. The mouse is on Bluetooth, which doesn't reach the report rate. The mouse refused Static, #44D62C." |
| Undo all, the report rate over Bluetooth | The reason is "The mouse is on Bluetooth, which doesn't reach the report rate." |
| Undo all could not begin | "Couldn't put back the settings." and the reason, as for a failed write |
| Undo all, on Device | "Puts every setting back to how it was at {time}. {n} settings have changed since.", with one: "1 setting has changed since." / "Every setting is as it was at {time}." / "Myelin Mouse has not changed this mouse since it opened." |
| Put back after Bluetooth | "The mouse lost its {settings} as it fell asleep on Bluetooth; Myelin Mouse put them back." / "The mouse lost its {settings} as it fell asleep on Bluetooth, and Myelin Mouse couldn't put them back." With one setting: "it" |
| App setting not saved | "Couldn't change this setting of Myelin Mouse. Windows didn't let Myelin Mouse save it, so nothing was changed." |
| Action set by other software (Overview) | "Set by other software: {controls}. Myelin Mouse leaves it as it is." · Buttons |
| Background, tray off | "Myelin Mouse closes when you close the window. Nothing runs in the background. Change this in the menu behind the three dots." |
| Background, tray on | "Myelin Mouse stays in the tray when you close the window.", then what is on: "Low battery notification at {n}%.", "Starts with Windows.", then "Change this in the menu behind the three dots." |
| Notification, tray off (Power) | "Needs Myelin Mouse in the tray, which is off. Switching this on asks to turn it on." |
| When the battery was read (Power) | "Read just now" in the first minute, "Read 1 minute ago", "Read {n} minutes ago", from an hour on "Read at 14:02" |
| Low battery (Windows) | "Mouse battery low" / "{mouse}: {n}% left. Replace or recharge its battery soon." At 5%: "{mouse}: {n}% left. It will switch off soon." |
| Tray tooltip | "Myelin Mouse · Battery {n}% · Stage {s}, {dpi} DPI" / "Myelin Mouse · {reason}" |
| Diagnostics, empty | "No exchanges yet." |
| Something unforeseen | "Couldn't change {setting}. Something went wrong; the details are in Diagnostics." |

In these sentences a setting has its own name. It stands at the beginning ("Sleep timer set to 5 min") or in the
middle ("Couldn't change the sleep timer."); after "its" the "the" goes ("The mouse lost its sleep timer"). Several
are joined with commas and "and".

| At the beginning | In the middle |
|---|---|
| Sensitivity stages | the sensitivity stages |
| Report rate | the report rate |
| Wheel light | the wheel light |
| Wheel light brightness | the wheel light's brightness |
| Sleep timer | the sleep timer |
| Low power mode threshold | the low power mode threshold |
| Left button, Right button | the left button, the right button |
| Wheel click | the wheel click |
| Wheel up, Wheel down | wheel up, wheel down |
| Thumb button, front | the front thumb button |
| Thumb button, back | the back thumb button |
| Top button | the top button |
| HyperShift button | the HyperShift button |

## Features beyond Lite

The interface shows only what works (D1). One exception, because people will look for these: under the drawing on the
Buttons screen, a single line, "Not in this version: second button layer (HyperShift), stage switching with the DPI
button, macros." Once the project has a published address, "See the roadmap." follows and links to the README's
roadmap.

Showing 1.x features as disabled "coming soon" controls is not done: they look broken, they promise dates, and they
cost design work for things that do not exist.

## Feasibility

Every control, and what stands behind it. "Verified" means tried on this mouse (FEATURES tags).

| Control | # | Behind it | Status |
|---|---|---|---|
| Stage values, add, remove, active stage | P2 | DPI stages get/set `0x04/0x86`, `0x04/0x06` | Verified |
| Current DPI kept equal to the active stage | P1 | DPI get/set `0x04/0x85`, `0x04/0x05` | Verified; whether a stages write alone moves it is to be confirmed |
| Separate horizontal and vertical | P1, P2 | The same commands carry X and Y | Verified |
| Report rate | P3 | `0x00/0x85`, `0x00/0x05` | Verified |
| Mouse button, keyboard key, media, nothing | B1–B4 | Button map `0x02/0x8C`, `0x02/0x0C`; types `0x01`, `0x02`, `0x0A`, `0x00` | Verified; a keyboard shortcut with a modifier has not been pressed yet |
| Wheel directions, Scroll | B5 | Same; "Scroll" is mouse button = the control's own id | Verified |
| HyperShift as a choice | B6 | Type `0x0C`, parameter `0x00` | Write verified; effect unknown, said in the interface |
| Unknown action kept | B1 | Raw bytes kept, never rewritten | Verified (survives read, write, re-read) |
| Lighting effects, color, speed | L1 | `0x0F/0x82`, `0x0F/0x02` | Verified: all six, and one Myelin Mouse does not offer, written and read back |
| Brightness | L2 | `0x0F/0x84`, `0x0F/0x04` | Verified |
| Battery | W1 | `0x07/0x80` | Verified |
| Sleep after | W2 | `0x07/0x83`, `0x07/0x03` | Verified |
| Low power mode from | W3 | `0x07/0x81`, `0x07/0x01` | Verified |
| Low battery notification | W4 | Battery read on a timer; Windows notification | Computer work |
| Identity | X1 | `0x00/0x81`, `0x00/0x82`, `0x00/0x84` | Verified |
| Diagnostics | X4 | A record of every exchange, kept by the program | Computer work |
| Synapse and drivers | X5 | Process list; Windows service list | Computer work: the service list named `RzCommon` and `RzDev_00b9` while they were installed, and none once they were removed (ARCHITECTURE.md, section 9). The real Synapse is seen starting and stopping, tried by hand |
| Undo all changes | X6 | The session backup and every write above | Computer work, built on verified commands |
| Tray icon | X7 | Drawn by the program at 16–32 px, set at run time; taskbar theme told by Windows; battery and stage reads | Computer work |
| Detecting no mouse, asleep | — | No device found; status `0x04` | Verified |

## Facts about the mouse

Questions about the mouse that this definition depends on, numbered because other documents refer to them: some
answered, some still open. An open one is checked with reads, or by writing back the value already there.

1. **Does writing the stages with an active stage also move the current DPI?** If not, both have to be written, which
   the program does in any case.
2. **Does the mouse accept any whole DPI from 100 to 18000,** or does it round? Checked by writing a stage's own value
   back, then a value off the 50-step, read back, and put back. **Answered: it keeps any whole DPI**; a stage written
   10 DPI off the step read back exactly (PROTOCOL.md).
3. **Does a keyboard shortcut with a modifier reach Windows?** One press of a control mapped to Ctrl+C over selected
   text (FEATURES, B2).
4. **Can Myelin Mouse reach the mouse over Bluetooth?** Read-only: connect over Bluetooth and look for the device.
   **Answered: yes, through a Bluetooth LE service of Razer's, not through HID.** Paired over Bluetooth, the mouse
   shows as `BSK V3 X HS`, HID vendor `068E`, product `00BA`; every one of its HID collections refuses the 90-byte
   feature report ("Incorrect function"). It also offers a GATT service of its own
   (`52401523-F97C-7F90-0E7F-6C6F4E36DB1C`, documented by the OpenSnek project), which Windows lets an ordinary
   program use, with Razer's drivers installed and Synapse closed. Read through it: battery, sleep timer, DPI stages
   and the active stage, brightness, low power level and serial, each equal to what the receiver reads (PROTOCOL.md,
   the Bluetooth channel). Myelin Mouse speaks it (Over Bluetooth, under connection states).
5. **How long does a write take, end to end?** Sets how long "writing..." is visible and whether it needs to show at
   all.
6. **Which battery values does the mouse report** as AA batteries drain (steps, jumps)? Read only, over time.
7. **What the mouse's low power mode does** (dims the light, lowers the report rate, nothing visible). The explanation
   in [Wording](#wording) stays neutral until this is known; it is watched for the next time the battery crosses the
   threshold.
8. **Do the tray's reads every 5 minutes cost the mouse anything?** Whether a read wakes a sleeping mouse or keeps it
   from sleeping, and so drains the battery. **Answered in part: reads do not keep it from sleeping.** It fell asleep
   while every setting was read every 2 minutes ([DISCOVERY.md](DISCOVERY.md)). Whether they cost a sleeping mouse
   anything is watched over a day with the sleep timer at its shortest; if reads do wake it, the tray reads only while
   the mouse is awake.
9. **Does a middle click on the tray icon reach the program?** No longer asked: only the left and the right click do
   something.
10. **Does Myelin Mouse work with Razer's drivers removed?** **Answered: yes.** Razer's own uninstaller, asked to
    remove Synapse and Chroma, also removes every Razer service and 11 of the 12 driver packages; the mouse's devices
    go to Windows' own drivers at once. So anyone who uninstalls Synapse is left without Razer's drivers. In that
    state, before a restart, `check.ps1 -Hardware` passed through the receiver. Then, each after a restart and through
    both the receiver and Bluetooth: with the drivers back and Synapse gone, and with every Razer driver removed, the
    whole hardware check passed. Myelin Mouse works with Razer's drivers and without them, and removing them changes
    nothing else about the mouse that the check can see. The way back is `tools/razer-drivers.ps1 -Restore` from the
    backup `-Backup` takes ([DISCOVERY.md](DISCOVERY.md)). The X5 guide is [LEAVING_SYNAPSE.md](LEAVING_SYNAPSE.md).
