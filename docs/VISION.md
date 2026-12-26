# Vision

What Myelin Mouse is for, and the decisions that shape it.

## Contents

- [Goal](#goal)
- [Decisions](#decisions)
- [Why a window of its own](#why-a-window-of-its-own)

## Goal

Free access to every feature of a Razer mouse without Razer Synapse, which is heavy, bloated and collects data,
shared as free software. The architecture is extremely modular: anyone must be able to add their own mouse, and the
features only that mouse has, without touching the rest of the project. As many of Synapse's features as possible
are here; [FEATURES.md](FEATURES.md) lists them and how far each has come.

The program uses as few resources as possible, both with the window open and in the background, and opens and runs very
fast.

## Decisions

| # | Subject | Decision |
|---|---|---|
| K1 | Platform | Windows only |
| K2 | Scope | Mice only. No other brands. A program for keyboards or headsets would be one of its own that begins as a copy of this one ([README](../README.md#a-myelin-keyboard-or-a-myelin-headset)) |
| K3 | Name | `myelin-mouse`, shown as "Myelin Mouse" |
| K4 | Language | English only: the program, the code, the comments and the documents |
| K5 | Licence | Free software: the GPL, version 3 only |
| K6 | Discovery record | How the commands were discovered is kept permanently and goes into the "Add your own mouse" guide ([ADD_YOUR_MOUSE.md](ADD_YOUR_MOUSE.md)), with the method, tools, sources and the mistakes made ([DISCOVERY.md](DISCOVERY.md)) |
| K8 | Target user | Technical users. Concepts (DPI, report rate, HyperShift and the like) still get short explanations: behind a "?", or as a short note in a fitting place |
| K9 | Background features | The program may stay in the tray, where it is light. Every background feature (per-game profile, macros, battery warning and the like) is switched on separately and starts off. While the tray is off, closing the window ends the program |
| K10 | Technology stack | Rust, and a window drawn with Windows' own functions (Win32, GDI). No browser engine and no toolkit (below) |
| K11 | How it is given out | One setup that installs into Program Files, updates in place and removes. No portable version |

## Why a window of its own

The basis of K10. A browser engine makes an interface quick to write, but it costs what the goal above does not allow:
several processes, far more memory than the program itself needs, and a longer wait until the window is there.

- **What the program needs is little:** a few pages, sliders, lists, a drawing of the mouse. Windows' own functions draw
  it, with no library for it.
- **It stays Rust,** so the window, the thread that owns the mouse and the write guard are one program, and the core has
  no second language beside it.
- **What it costs:** controls, layout, the keyboard and the words for a screen reader are the program's own work, and so
  are their tests ([ARCHITECTURE.md](ARCHITECTURE.md)).

How it looks and behaves follows the rules of small programs that do one thing: nothing to set up, one key for each job,
English only, light or dark as Windows is, and nothing running while nothing happens.
