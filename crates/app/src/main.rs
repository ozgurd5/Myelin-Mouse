//! Myelin Mouse: the window, its controls and screens, and the tray (ARCHITECTURE.md).
#![windows_subsystem = "windows"]

mod controls;
mod frame;
mod model;
mod screens;
mod tray;

use std::env;
use std::io::Write as _;
use std::sync::Arc;
use std::time::Duration;

use frame::ask::{self, No};
use frame::state::State;
use frame::{draw, hidden, win, Frame, Started};
use model::Model;
use myelin_host::{Beats, Outside, Paths, Store};

fn main() {
    let started = started();
    #[cfg(any(feature = "recorded", feature = "dev-faults"))]
    frame::asked::listen();
    let Outside { connect, system } = myelin_host::outside();
    let Some(paths) = Paths::usual() else {
        ask::ask(
            None,
            "Myelin Mouse can't start.",
            "Windows doesn't say where programs keep their files.",
            &[],
            No::Close,
        );
        return;
    };
    // One that measures itself is beside the others, whoever is running.
    let only = if started.bench { None } else { hidden::be_the_only(&paths.instance_name(), started.tray) };
    if only.is_none() && !started.bench {
        return;
    }
    let store = Store::open(paths.settings.clone());
    if !started.bench {
        // The program may have been moved. When Windows refuses, the page with the setting shows what is so.
        let _ = store.agree_with_windows(&*system);
    }
    if started.tray && !store.settings().tray {
        // An entry of Windows that was left from before: with neither window nor icon nobody would find the program.
        return;
    }
    let Some(window) = hidden::make(&paths.instance_name()) else { return };
    // A window belongs to its thread, but anybody may post to it.
    let address = window.0 as usize;
    let wake = Box::new(move || {
        win::post(windows::Win32::Foundation::HWND(address as *mut _), hidden::WAKE, 0, 0);
    });
    let theme = hidden::theme_now(&*system, started.dark);
    let host = myelin_host::start(&paths, connect, Arc::clone(&system), Beats::usual(), wake);
    if started.tray {
        // It takes the window for open until it hears otherwise, and would look and read as often as with one.
        host.0.window_open(false);
    }
    let model = Model::new(host.0.snapshot(), store, Arc::clone(&system));
    let state = State::new(model, host, screens::all(started.first), Box::new(tray::Tray::new(window)), theme);
    let frame = Frame::make(state, system, draw::family(!started.without_font), started);
    frame.listen(window);
    Frame::register_windows();
    if started.tray {
        frame.color_menus();
    } else {
        frame.open_window(Some(started));
    }
    if started.bench {
        let mut out = std::io::stdout();
        let _ = writeln!(out, "{} first picture", measured());
        if frame.run_until_read(Duration::from_secs(10)) {
            let _ = writeln!(out, "{} with the mouse", measured());
        }
        frame.leave(Duration::ZERO);
    }
    // For whoever adds a mouse with a feature of its own: how such settings look, without that mouse.
    #[cfg(feature = "recorded")]
    if env::args().any(|word| word == "--own-settings") && frame.run_until_read(Duration::from_secs(10)) {
        frame.show_own_settings();
    }
    frame.run();
}

fn started() -> Started {
    let mut started = Started::default();
    for word in env::args().skip(1) {
        match word.as_str() {
            // For measuring: the time to the first picture and to that with the mouse are written out, then it ends.
            "--bench" => started.bench = true,
            // The window does not take the keyboard.
            "--quiet" => started.quiet = true,
            "--dark" => started.dark = Some(true),
            "--light" => started.dark = Some(false),
            "--tray" => started.tray = true,
            #[cfg(feature = "recorded")]
            "--trial" => started.first = screens::First::Trial,
            #[cfg(feature = "recorded")]
            "--controls" => started.first = screens::First::Controls,
            #[cfg(feature = "recorded")]
            "--without-font" => started.without_font = true,
            _ => {}
        }
    }
    started
}

/// How long the program needed up to here, and the memory it has.
fn measured() -> String {
    use windows::Win32::Foundation::FILETIME;
    use windows::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX};
    use windows::Win32::System::SystemInformation::GetSystemTimePreciseAsFileTime;
    use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};

    let (mut made, mut ended, mut kernel, mut user) = Default::default();
    let mut memory = PROCESS_MEMORY_COUNTERS_EX::default();
    let size = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
    // SAFETY: everything that is written to lives here, and the size of the structure goes with it.
    let now = unsafe {
        let me = GetCurrentProcess();
        let _ = GetProcessTimes(me, &mut made, &mut ended, &mut kernel, &mut user);
        let _ = K32GetProcessMemoryInfo(me, (&raw mut memory).cast(), size);
        GetSystemTimePreciseAsFileTime()
    };
    let ticks = |t: FILETIME| (u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime)) as f64;
    let mb = |bytes: usize| bytes as f64 / 1_048_576.0;
    format!(
        "{:.1} ms {:.1} MB private {:.1} MB working set",
        (ticks(now) - ticks(made)) / 1e4,
        mb(memory.PrivateUsage),
        mb(memory.WorkingSetSize)
    )
}
