//! What is asked of Windows itself. Everything goes through [`System`], so a test can neither see nor change what the
//! person at the computer has.

#[cfg(any(feature = "recorded", feature = "dev-faults"))]
pub mod pretended;
#[cfg(any(test, not(feature = "recorded")))]
mod synapse;
#[cfg(any(test, not(feature = "recorded")))]
mod toast;
#[cfg(any(test, not(feature = "recorded")))]
mod windows;

#[cfg(not(feature = "recorded"))]
pub(crate) use windows::Windows;

/// The id under which Windows knows the app: its notifications, and its button on the taskbar.
pub const APP_ID: &str = "Myelin.Mouse";
/// The app's name: on its notifications, and of its entry among the programs that start with Windows.
pub const APP_NAME: &str = "Myelin Mouse";

/// Windows, as far as the app needs it. `synapse_runs` is asked from the worker's thread, the rest from the window's;
/// none of it takes longer than a moment.
pub trait System: Send + Sync {
    /// Whether Razer Synapse runs now. Asked right before anything is written.
    fn synapse_runs(&self) -> bool;

    /// Razer's kernel drivers in use on this computer, sorted. Only read.
    fn razer_drivers(&self) -> Vec<String>;

    /// What Windows starts at sign-in for the app, if anything.
    fn run_entry(&self) -> Option<String>;

    /// Writes or removes that entry. Removing one that is not there is no error.
    fn set_run_entry(&self, command: Option<&str>) -> Result<(), String>;

    /// Shows a notification of Windows. It comes when Windows has it ready; whether it did is not known.
    fn notify(&self, title: &str, body: &str);

    /// Removes the app's name from where Windows looked it up for the notifications.
    fn forget_notifier(&self);

    /// Whether "Enhance pointer precision" is on: it speeds the pointer up by the size of each report, so more over
    /// Bluetooth, whose reports are fewer and larger.
    fn pointer_precision(&self) -> bool;

    /// Switches it on or off, at once and for later sign-ins.
    ///
    /// Windows tells every window of it before this returns, the caller's own too, whose procedure so runs inside this
    /// call: it must not need anything the caller holds.
    fn set_pointer_precision(&self, on: bool) -> Result<(), String>;

    /// Whether programs are light. True where Windows does not say.
    fn apps_use_light_theme(&self) -> bool;

    /// Whether the taskbar is light. False where Windows does not say: before 10 1903 it is always dark.
    fn taskbar_is_light(&self) -> bool;

    /// The two colours of the high contrast mode; `None` while it is off.
    fn high_contrast(&self) -> Option<HighContrast>;

    /// The hour, minute and second that a clock here showed `at_ms` milliseconds after the start of 1970 (UTC). Counted
    /// with the summer time that holds now, so a time from before the clocks were changed is an hour off.
    fn local_time(&self, at_ms: u64) -> (u8, u8, u8);

    /// What stands on the key at this place of the keyboard in the layout now in use: the capital of a letter, else
    /// what the key types alone. The place is a scan code, `0xE0xx` for an extended key. `None` for a key that types
    /// nothing one can see. The layout is that of the thread that asks, so this is for the window's.
    fn letter_at(&self, scan: u16) -> Option<char>;
}

/// The time of day a number of milliseconds after a midnight.
const fn time_of_day(ms: u64) -> (u8, u8, u8) {
    let seconds = ms / 1000 % 86_400;
    ((seconds / 3600) as u8, (seconds / 60 % 60) as u8, (seconds % 60) as u8)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HighContrast {
    pub background: [u8; 3],
    pub text: [u8; 3],
}

/// The command Windows runs at sign-in: this program, in the tray.
#[must_use]
pub fn run_command() -> Option<String> {
    let exe = std::env::current_exe().ok()?;
    Some(format!("\"{}\" --tray", exe.display()))
}

/// The three values of "Enhance pointer precision" as Windows' own dialog writes them: two thresholds, then the
/// acceleration.
#[must_use]
pub const fn precision_values(on: bool) -> [i32; 3] {
    if on {
        [6, 10, 1]
    } else {
        [0, 0, 0]
    }
}
