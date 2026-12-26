# Design

How Myelin Mouse looks. What every screen says and does comes from [`docs/PRODUCT.md`](../docs/PRODUCT.md); this
folder decides only its appearance: a small Windows program, plain areas and lines, one font, and Razer's green as the
only color of its own.

## Contents

- [The pages](#the-pages)
- [Color](#color)
- [Letters](#letters)
- [Sizes](#sizes)
- [Controls](#controls)
- [Messages and questions](#messages-and-questions)
- [Signs and icons](#signs-and-icons)
- [Rules for the program](#rules-for-the-program)
- [Notes](#notes)

## The pages

In [`system/`](system). Open the two HTML files in Edge or Chrome on Windows, with JetBrains Mono NL installed. They
need no build and load nothing from the network.

| File | What it holds |
|---|---|
| [`screens.html`](system/screens.html) | The whole window: every screen, connection state, menu, message, question, the tray menu and Features |
| [`components.html`](system/components.html) | Every control in all its states, every color with its measured contrast, the tray icon and the program icon at every size |
| [`tokens.css`](system/tokens.css) | Every color and shared size. The only place where a color of the program stands |
| [`app.css`](system/app.css) | The parts, made only of those colors: areas, lines, letters and curves, as Win32 can draw them |
| [`tray-icon.js`](system/tray-icon.js) | Draws the tray icon at its real pixel size: the rules the program follows |

**screens.html** has a bar above the window, no part of the program, that chooses what is shown. The same choice
stands in the address, so a picture can be named:

| In the address | Values |
|---|---|
| `screen` | `overview`, `performance`, `buttons`, `lighting`, `power`, `device` |
| `theme` | `dark`, `light`, `contrast` (Windows' high contrast) |
| `size` | `smallest`, `first`, `narrow-125`, `narrow-150` (the work area of a small monitor at 125 and 150%), `narrow-300` (that of a screen 1920 wide at 300%) |
| `state` | `looking`, `no-mouse`, `asleep`, `synapse`, `lost` |
| `over` | `receiver`, `bluetooth` |
| `stages`, `select`, `kind`, `keys`, `effect`, `mouse` | What the mouse holds and what is chosen, the longest values among them |
| `show` | Messages, menus, questions and special cases, several joined with a comma: `show=confirmed,two-failed` |
| `gray=1` | Without color, to see that nothing is told by color alone |
| `sizes=1` | A table with the place and size of every part, in units from the corner of the window's inside |

For example `screens.html#screen=buttons&select=thumb_front&kind=key&sizes=1`. Below the window the page says whether
anything is cut, lies over something else, or reaches outside its area.

## Color

The colors are those of the Simple apps, a dark and a light set, with green in place of their blue. The program uses
the set Windows is set to.

| Name | Dark | Light | Used for |
|---|---|---|---|
| `back` | `#1E1F22` | `#FFFFFF` | Windows and screens |
| `bar` | `#2B2D31` | `#F3F4F6` | The bar, buttons at rest, messages |
| `hot` | `#393C41` | `#E2E5E9` | What is pointed at |
| `on` | `#4B4F56` | `#D0D6DD` | What is pressed, and the button of an open menu or window |
| `field` | `#242529` | `#FFFFFF` | Where something is typed |
| `text` | `#DADDE2` | `#1F2328` | Words |
| `muted` | `#9198A1` | `#656D76` | Explanations, units |
| `line` | `#3D444D` | `#D1D9E0` | Separates, means nothing |
| `frame` | `#757C86` | `#868E96` | The edge of a control |
| `off` | `#5C6169` | `#ACB2BA` | What cannot be used now |
| `accent` | `#44D62C` | `#1C7510` | What is chosen, the keyboard's place, links |
| `heading` | `#6BE257` | `#17660C` | Headings |
| `selection` | `#234F1B` | `#C3EFBB` | The ground of what is chosen |
| `danger` | `#FF7B72` | `#CF222E` | A failure |
| `notice` | `#FFA657` | `#8A5C00` | A caution |

Razer's green (`#44D62C`) is too light for words on white, so the light theme has a darker one.

**Contrast**, dark / light. A word needs 4.5 to 1, a sign or the edge of a control 3 to 1 (WCAG 2.2, 1.4.3 and
1.4.11). components.html measures every pair in use from the live colors; a pair in bold is used for signs only, and
one left out is not used at all.

| | `back` | `bar` | `field` | `hot` | `on` | `selection` |
|---|---|---|---|---|---|---|
| `text` | 12.10 / 15.80 | 10.13 / 14.35 | 11.24 / 15.80 | 8.13 / 12.50 | 6.04 / 10.79 | 6.99 / 12.33 |
| `muted` | 5.66 / 5.25 | 4.74 / 4.77 | 5.26 / 5.25 | **3.80 / 4.15** | | **3.27 / 4.09** |
| `accent` | 8.55 / 5.83 | 7.16 / 5.30 | 7.95 / 5.83 | 5.75 / 4.61 | **4.27 / 3.98** | 4.94 / 4.55 |
| `heading` | 9.92 / 7.14 | 8.30 / 6.49 | | | | |
| `danger` | 6.54 / 5.36 | 5.47 / 4.87 | | | | |
| `notice` | 8.51 / 5.81 | 7.12 / 5.28 | | | | |
| `frame` | 3.91 / 3.32 | 3.27 / 3.02 | 3.63 / 3.32 | | | |

What follows from it:

- On `hot`, `on` and `selection` every word is `text`: a muted word changes when its row is pointed at or chosen.
  Accent on `on`, and muted on `hot` and `selection`, are signs only.
- The edge of a button is `frame`, pointed at `muted`, pressed `text`. A field, a check box and a radio button keep
  their ground when pointed at; only the edge changes. Edges inside a chosen row are `text`.
- `off` has less contrast on purpose; the reason stands beside the control in `muted`.

**Nothing is told by color alone.** What is chosen has a strip 3 wide beside its ground, or a dot or tick; the active
stage says "active"; a failure and a caution have a sign and a strip and say it in words; a control with a changed job
has a dashed outline. There is no color for success: the message says it.

**High contrast.** None of these colors: only those Windows names, listed in tokens.css. What is pointed at then
changes its words and edge instead of its ground, or it would look chosen, and a chosen row needs no strip.

## Letters

JetBrains Mono NL, under the SIL Open Font License: 13 for everything, 15 bold for headings. Nothing is smaller. In 13
every letter is exactly 8 units wide at 100, 125, 150 and 200%, so the width of a text is its number of letters times
8; a line is 18 high. For 15 bold count 9.4 a letter. (In a browser the letters are 7.8 wide; the pages add the rest.)
Windows' own parts (title bar, menus, tooltips, questions) keep Windows' font.

## Sizes

In units of 1/96 inch, multiplied by the scale of the window. `sizes=1` gives those of every part.

| Part | Size |
|---|---|
| The window | 960 x 600 at least, 1080 x 760 at first, both with title bar and edges, and never larger than the work area |
| Bar | 40 and a line of 1; its buttons 32 x 30, their signs 16 |
| Navigation | 140 wide with its line; rows 28 |
| Line under the bar | 40: the screen's sentence; 53 where it needs two lines |
| Confirmation | As wide as its words, at most 520; 44 with one line of words, 18 more for each further one. 29 from the right edge of the window, 12 from the lower one; its line 3 |
| Screen | 20 free at the left, 12 at the right, then 17 always kept for the scroll bar: 755 wide in the smallest window |
| Sections | 16 between them; headings 28 |
| Button, field, drop-down | 28 |
| Row of a list, radio button, check box | 26; their box 16 |
| Stage | 36, with two values 64 |
| "?" | 18, in an area of 24 |
| Overview | Two columns with 28 between them. Narrower than 628 one: This mouse, Sensitivity, Lighting, Buttons |
| Sensitivity stages | Narrower than 600 the check box stands below the heading |
| Effect | Joined buttons of 90 each. Without room for all of them, radio buttons in three columns |
| Buttons screen | Labels 160, panel 248. Narrower than 755 the panel stands below the drawing, narrower than 554 its choices below its list |
| Features | 720 x 620 |

There is no shadow, no gradient but that of the hue slider, and no motion but that of the line of a confirmation.

## Controls

- **States.** Rest, pointed at, pressed, cannot be used, and the keyboard's place: a frame 2 wide in accent, 1 outside
  the control, 2 around a slider's knob, inside the row in a list. All are in components.html.
- **A slider** is a line 4 high, filled in accent up to its knob of 10 x 20. That of the stages leaves out some of its
  marks when it is narrower than 300.
- **A list** whose rows show more (the kinds of action, the navigation) marks the chosen row with ground and strip.
  **Radio buttons** show what the mouse holds. **A row of choices** (report rate, effect, speed) is a group of joined
  buttons.
- **The drawing of the mouse** comes from the mouse's file in [`devices/`](../devices). Lines go from each label to
  its control, are drawn above it, end in a small dot on it, and never cross. It is made smaller when the room is
  narrow; the labels are not.
- **The dimmed screen** (the mouse stopped answering) shows its values in `muted` and the rest in `off`.

## Messages and questions

- A confirmation is a card over the lower right corner of the screen, on the ground of the bar, with a frame. It moves
  nothing. The line at its lower edge, in accent, grows shorter from the right as its time goes by, and stands still
  while the pointer or the keyboard is on the card. With Windows' animations switched off there is no line.
- A failure has a row of its own under the bar and pushes the screen down.
- Questions, menus and tooltips are Windows' own. The pages draw them near enough for a picture; the program names
  none of their colors.

## Signs and icons

**Signs** are letters of Segoe MDL2 Assets, a font every Windows 10 and 11 has: 16 high, in the color of the text
beside them.

| Sign | Code | Sign | Code |
|---|---|---|---|
| Refresh | `E72C` | Overview | `E80F` |
| Features (ⓘ) | `E946` | Performance | `EC4A` |
| Menu ("...") | `E712` | Buttons | `E962` |
| Close | `E711` | Lighting | `E706` |
| Remove | `E74D` | Power | `E945` |
| Locked | `E72E` | Device | `E950` |
| Caution | `E7BA` | No mouse | `E88E` |
| Failure | `E783` | Asleep | `E708` |
| Done, put back | `E73E` | Synapse running | `E769` |

A bin removes something, a cross only closes a message.

**Small signs are lines**, not letters: at 10 and 12 high only a shade would be left of the font's thin strokes, most of
all in the light theme. These are the tick in a check box (1.75 wide), the arrows of links, of drop-downs and of what
opens and closes (1.5 wide), and the lock before "Left click" on the drawing. The lock in the panel of the left button is
as large as the other signs and stays the letter.

**The program icon** is a white sign on a green plate (`#228614`) with transparent corners. Its source is
[`icon/icon.svg`](icon/icon.svg). At 16, 20 and 24 it is drawn on whole pixels: [`icon-16.svg`](icon/icon-16.svg),
[`icon-20.svg`](icon/icon-20.svg) and [`icon-24.svg`](icon/icon-24.svg). The program's file, `crates/app/icon.ico`,
holds 16, 20, 24, 32, 40, 48 and 64 pixels uncompressed and only 256 as PNG, because unpacking a PNG makes the
program's start slower.

**The tray icon** is white on a dark taskbar and black on a light one, drawn for 16, 20, 24 and 32 pixels each. Its
digits are bars on whole pixels, about 0.7 of the icon high, and a mark never takes a bar away. Its two marks are the
only colors: `#F5A524` for a low battery and `#9AA0AA` for a mouse that is not reached, each with its own sign in
`#111111`.

## Rules for the program

What a picture cannot show:

- **A screen reader** is told name, role and value of every control, the word "writing...", every message, and the
  name of the screen when it opens, because no title above the screen says it.
- **The room for the longest value is always kept,** in the bar too, so nothing jumps when a value changes.
- **A shortcut may break only behind a plus:** `Ctrl+Shift+Alt+Win+Print Screen` takes two lines beside the drawing.
  What needs more ends in "...", and stands whole in the panel.
- **The wheel's light** is drawn in the mouse's own color on black in both themes, always with its name beside it.
- **No comparison with Razer Synapse** anywhere in the interface (PRODUCT.md, D7).
- **Text is UTF-8.** A sign shown as two odd characters is an encoding fault in a file, never a font fault.

## Notes

- **No Razer imagery.** The drawing of the mouse is Myelin Mouse's own, schematic and simplified. There is no Razer
  logo.
- **Windows 10 and 11.** The pages show the title bar and edges of Windows 10. On Windows 11 they are Windows 11's,
  and the inside is the same.
