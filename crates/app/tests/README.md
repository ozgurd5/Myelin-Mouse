# Tests of the window

They start the program as it is built, do with it what a person does, and look at what a person would see. No mouse is needed: the program has a
recorded one in it, which holds bytes and answers as the real one does (`crates/host/src/recorded`).

```powershell
cargo test -p myelin-app --features recorded,dev-faults --test frame                  # one file
cargo test -p myelin-app --features recorded,dev-faults --test frame the_menu         # the tests of it with this in their name
powershell -ExecutionPolicy Bypass -File tools\check.ps1                              # everything, before a commit
```

A plain `cargo test`, without the feature `recorded`, leaves these files out and says nothing of it. `check.ps1` counts them.

## Nothing reaches the person at the computer

Every test begins with `hidden()`. The first one starts the test program again on a desktop of its own, which nobody sees, in a job that ends
everything with it. On top of that:

- **Input is posted as messages.** Pointer, keyboard and clipboard are nobody else's. `apart.rs` looks that the program itself cannot send real input.
- **A program is read before it is started.** Without the mark of the recorded mouse it is refused, as it would reach the real mouse and change
  Windows' settings. Every build lies at the same path, whatever it was built with, so the file is also held until the tests end.
- **A watcher** looks every 50 ms whether a window or the clipboard of the tests has come to the person's desktop, and ends them if so.
- **Settings and backups** lie in a `Home`, a temporary folder that goes with the test. One that cannot be removed fails it.
- **The clipboard** belongs to more than a desktop. What copies stands in `copying.rs`, whose tests begin with `hidden_with_clipboard()`. UI Automation
  finds nothing there, so what a screen reader is told is tried in another file.

## What only the visible screen shows

On the hidden desktop Windows draws no menus, and a message posted to a window goes past what a real press goes through: being
brought to the front, the title, the scroll bar. A menu that stays white, or a window that gives its keyboard away in the middle
of a press, passes every test there. `seen.rs` looks at that: `tools\check.ps1 -Screen` opens the program on the visible screen and
goes through all of it for a few minutes with the real pointer and the real keyboard (`common/hand.rs`). It has three parts:
`dark` presses every control in the smallest window, `light` looks at everything in the other theme, and `tray` begins with
nothing but the icon in the taskbar. `MYELIN_SEEN_ONLY` names one of them to run alone, or how the names of the wanted steps
begin, such as `Buttons`. A step that fails is told with what it saw, and the next one begins anew. What could be used and was not
is listed as `NOT TRIED`.

What stands on the screen is compared with what the window draws when it is asked. Beside its icon, and the arrow of the taskbar
that hides it, only what is the program's own is pressed, and never *Copy*. It ends when somebody moves the mouse, and keeps
pictures, and what it told in `told.txt`, where `MYELIN_PICTURES` names a folder. Run it after a change to windows, menus or
focus.

## A test

```rust
//! What this file is about, in one sentence.

mod common;

use common::{hidden, until_so, App, Home, Pretend};
use windows::Win32::UI::Input::KeyboardAndMouse::VK_F5;

#[test]
fn a_value_changed_outside_is_there_after_a_refresh() {
    hidden();
    let home = Home::new();
    let app = App::start_outside(&home, &[], "bluetooth");
    app.steer("exchanges");
    app.steer("hold 07/83 0258");
    app.press(VK_F5, &[]);
    until_so("the sleep timer is read", || app.steer("exchanges").contains("07/83"));
    assert_eq!(app.pretend(Pretend::Failures), 0);
}
```

On a screen everything is found by its role and its name, as a screen reader is told them:

```rust
let app = App::on(&home, "Lighting");
app.group("Effect").choose("Spectrum");
app.message("Wheel light set to Spectrum").button("Undo").click();
```

- **`common/parts.rs`** waits for what is asked for, and fails with a list of what is there instead. A part can be clicked, pointed at, reached with
  `Tab` (`focus`), dragged (`drag_to`), typed into (`type_text`, `enter`), and asked (`number`, `text`, `chosen`, `is_ticked`, `is_grey`).
- **`app.writes(|| ...)`** gives every write that reached the mouse meanwhile; an empty list shows that nothing was sent.
- **`common/menu.rs`**: `button("Menu").menu().choose(&["Features"])`, `app.question().answer("Cancel")`.
- **`common/screen.rs`** has what holds for every screen. Each screen's file begins with it. `place` tells where a part stands, to be compared with the
  design, and `faults` what is cut, lies over something else or reaches out of the page.
- **`App::start`** waits until the mouse is read. `start_outside` begins with another mouse or another Windows.
- **`app.steer`** tells the mouse and Windows what happens, or asks them. All words stand at the top of `crates/host/src/steer.rs`: `asleep`,
  `refuse 04/06`, `stop at write`, `light apps on`, and many more.
- **`app.asks("parts")`** gives every part of the window as a screen reader is told it: role, name, value, place. `app.state()` says what is open,
  what is being written and which messages stand there. Both are described at the top of `src/frame/asked.rs`.
- **What was written is asked of the mouse** (`holds 04/86`), not of the window. That nothing was written is shown by `exchanges`.
- **The real keyboard has no part in a test.** Windows tells it to the program on this desktop too, so a key held by whoever works here would count.
  `App` tells its program which keys are held: none, but those given to `press`. `app.steer("keys real")` lets the real one count again, and
  `app.somebody_types()` has modifiers go down and up beside a test. Windows' own menus and fields still ask the real one.
- **A test that runs for four minutes hangs.** Its test program ends then and names every test that had not ended.
- **Never wait a fixed time for something to happen.** `until` and `until_so` go on as soon as it is so, and fail after ten seconds with the line of
  the test that waited.
- **`Picture`** (`common/picture.rs`) is what the window looks like. A picture of something in motion proves nothing.
- **`common/reader.rs`** reads the window as a screen reader does. Only one can do so at a time, so its tests wait for each other: use it for what a
  screen reader is told, not to find things. A test that hears of the keyboard (`listen_to_keyboard`) begins with `hidden_alone()` and has its test
  program to itself: Windows connects it to the programs of all other tests too, and there a reader's press would move the keyboard.

- **A test that minimizes a window** begins with `hidden_to_minimize()`. Minimizing waits for Windows' window manager, which draws every desktop: 2 ms
  on a quiet computer, and up to 12 seconds were seen while a hundred tests opened and closed windows. So these tests take turns, over all copies
  of the project, and wait half a minute for an answer where others wait ten seconds. **Never load the window manager on purpose**, not to find
  a fault either: the desktop of the person at the computer waits for it too.
- **A confirmation waits in a test until it is closed**, though it goes after 3 seconds for a person. A test of its time says
  `app.steer("messages go")` first, and `messages still` for a Windows without animations. `app.state()["time_left"]` tells what is left of it.
- **What stands only for a time** can be gone before a test looks, on a busy computer. Such a test measures how long its own steps took, and tries
  again when they took too long: then nothing was tried.

A test of a repair has to fail on the state before it. Try that once: take the repair out, see the test fail, put it back.

## The files

One file for each part of the window, and each is a program of its own: they run beside each other, and none waits for another to be linked. Who
works on a part writes in its file. `common/` belongs to all of them, so a helper begins in the file that needs it and moves there when a second
one does. A new file needs its entry in `Cargo.toml`, with `required-features = ["recorded"]`.

| File | What it tries |
|---|---|
| `frame.rs` | Window, bar, list of screens, menu, Features, messages, start and end, and the turn of `common/turn.rs` |
| `reader.rs` | What a screen reader is told |
| `parts.rs` | The finding and using of parts itself, on the page that has every control |
| `overview.rs`, `performance.rs`, `device.rs`, `buttons.rs`, `lighting.rs`, `power.rs`, `tray.rs` | Each screen, and the icon beside the clock |
| `looks.rs` | What a person sees and does on every screen: how the page moves under the hand, and that what is drawn tells what it is there to tell |
| `wording.rs` | The texts: what the program says against `docs/PRODUCT.md` and the design, and the rules they follow |
| `copying.rs` | What goes to the clipboard |
| `timing.rs` | What takes seconds or must be quick. `check.ps1` runs it last and alone: beside others it could fail for nothing |
| `standard.rs` | Colors, sizes and keys of the program against `design/system/tokens.css` and `docs/PRODUCT.md`, and all of them against the standard of the Simple apps, when `SIMPLE_STANDARD` names its `standard.json` |
| `apart.rs` | The locks of this page |
| `taskbar.rs` | That an icon beside the clock can be tried here. The hidden desktop has no taskbar, and Windows then refuses an icon; `common/taskbar.rs` puts a stand-in up, tells what the icon shows, and clicks on it |
| `care.rs` | Rehearses the trial on the mouse: whatever happens in it, the mouse is put back |

Four are no tests, and `cargo test` leaves them alone:

- **`compare.rs`** tells whether one build starts slower or takes more memory than another: `check.ps1 -Compare <old.exe>`.
- **`trial.rs`** changes the mouse that is attached, and puts it back: `check.ps1 -Hardware`. Without that script it does nothing.
- **`setup.rs`** installs, updates and removes the program, with setups made for it: `installer\test.ps1`.
- **`pictures.rs`** draws the pictures of the README anew, for when what they show has changed: `tools\pictures.ps1`.
