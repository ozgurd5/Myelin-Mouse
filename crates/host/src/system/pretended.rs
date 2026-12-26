//! A Windows that only remembers what it was asked and answers what it was told, for tests.

use std::sync::{Mutex, MutexGuard};

use super::{time_of_day, HighContrast, System};

/// What the pretended Windows can be told to refuse.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    RunEntry,
    Precision,
}

#[derive(Debug, Default)]
struct State {
    synapse: bool,
    synapse_looks: usize,
    drivers: Vec<String>,
    run_entry: Option<String>,
    precision: Option<bool>,
    dark_apps: bool,
    light_taskbar: bool,
    contrast: bool,
    minutes_ahead: i32,
    turkish_keyboard: bool,
    refused: Vec<Refusal>,
    asked: Vec<String>,
}

/// At first: no Synapse, no driver of Razer's, no entry, precision off, light programs, a dark taskbar,
/// clocks that show UTC, a US keyboard.
#[derive(Debug, Default)]
pub struct Pretended(Mutex<State>);

impl Pretended {
    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Synapse runs from now on, or no longer.
    pub fn synapse(&self, runs: bool) {
        self.state().synapse = runs;
    }

    /// How often Synapse was looked for.
    #[must_use]
    pub fn synapse_looks(&self) -> usize {
        self.state().synapse_looks
    }

    pub fn drivers(&self, names: &[&str]) {
        self.state().drivers = names.iter().map(|&name| name.to_owned()).collect();
    }

    /// Somebody else changes the entry that starts the app.
    pub fn hold_run_entry(&self, command: Option<&str>) {
        self.state().run_entry = command.map(str::to_owned);
    }

    /// Somebody else switches "Enhance pointer precision".
    pub fn precision(&self, on: bool) {
        self.state().precision = Some(on);
    }

    pub fn light_apps(&self, on: bool) {
        self.state().dark_apps = !on;
    }

    pub fn light_taskbar(&self, on: bool) {
        self.state().light_taskbar = on;
    }

    /// High contrast: white on black.
    pub fn contrast(&self, on: bool) {
        self.state().contrast = on;
    }

    /// How many minutes the clocks here are ahead of UTC.
    pub fn minutes_ahead(&self, minutes: i32) {
        self.state().minutes_ahead = minutes;
    }

    /// The keyboard has the Turkish Q layout from now on, or the US one again.
    pub fn turkish_keyboard(&self, on: bool) {
        self.state().turkish_keyboard = on;
    }

    pub fn refuses(&self, what: Refusal, on: bool) {
        let refused = &mut self.state().refused;
        refused.retain(|&other| other != what);
        if on {
            refused.push(what);
        }
    }

    /// Every change asked for so far, in order and in words.
    #[must_use]
    pub fn asked(&self) -> Vec<String> {
        self.state().asked.clone()
    }

    fn ask(&self, words: String, refusal: Option<Refusal>, change: impl FnOnce(&mut State)) -> Result<(), String> {
        let mut state = self.state();
        state.asked.push(words);
        if refusal.is_some_and(|refusal| state.refused.contains(&refusal)) {
            return Err("the pretended Windows refused".into());
        }
        change(&mut state);
        Ok(())
    }
}

impl System for Pretended {
    fn synapse_runs(&self) -> bool {
        let mut state = self.state();
        state.synapse_looks += 1;
        state.synapse
    }

    fn razer_drivers(&self) -> Vec<String> {
        self.state().drivers.clone()
    }

    fn run_entry(&self) -> Option<String> {
        self.state().run_entry.clone()
    }

    fn set_run_entry(&self, command: Option<&str>) -> Result<(), String> {
        let words = command.map_or_else(|| "run entry removed".to_owned(), |c| format!("run entry {c}"));
        self.ask(words, Some(Refusal::RunEntry), |state| state.run_entry = command.map(str::to_owned))
    }

    fn notify(&self, title: &str, body: &str) {
        let _ = self.ask(format!("notify {title} | {body}"), None, |_| ());
    }

    fn forget_notifier(&self) {
        let _ = self.ask("notifier forgotten".into(), None, |_| ());
    }

    fn pointer_precision(&self) -> bool {
        self.state().precision == Some(true)
    }

    fn set_pointer_precision(&self, on: bool) -> Result<(), String> {
        let words = format!("precision {}", if on { "on" } else { "off" });
        self.ask(words, Some(Refusal::Precision), |state| state.precision = Some(on))
    }

    fn apps_use_light_theme(&self) -> bool {
        !self.state().dark_apps
    }

    fn taskbar_is_light(&self) -> bool {
        self.state().light_taskbar
    }

    fn high_contrast(&self) -> Option<HighContrast> {
        self.state().contrast.then_some(HighContrast { background: [0; 3], text: [255; 3] })
    }

    fn local_time(&self, at_ms: u64) -> (u8, u8, u8) {
        time_of_day(at_ms.saturating_add_signed(i64::from(self.state().minutes_ahead) * 60_000))
    }

    fn letter_at(&self, scan: u16) -> Option<char> {
        // Beside the numbers every layout has the same.
        if let Some((_, key)) =
            [(0x37, '*'), (0x4A, '-'), (0x4E, '+'), (0xE035, '/')].iter().find(|(at, _)| *at == scan)
        {
            return Some(*key);
        }
        let rows = if self.state().turkish_keyboard { &TURKISH } else { &US };
        rows.iter().find_map(|(first, keys)| keys.chars().nth(usize::from(scan.checked_sub(*first)?)))
    }
}

/// The keys of a layout, row by row: the scan code of the first, then what stands on each.
type Rows = [(u16, &'static str); 5];
pub(super) const US: Rows =
    [(0x02, "1234567890-="), (0x10, "QWERTYUIOP[]"), (0x1E, "ASDFGHJKL;'`"), (0x2B, r"\ZXCVBNM,./"), (0x56, r"\")];
pub(super) const TURKISH: Rows =
    [(0x02, "1234567890*-"), (0x10, "QWERTYUIOPĞÜ"), (0x1E, "ASDFGHJKLŞİ\""), (0x2B, ",ZXCVBNMÖÇ."), (0x56, "<")];

/// Windows for a trial with the real mouse: what only reads asks the real one, and whatever would change something is
/// pretended, always, so that a trial can never change what the person at the computer has.
///
/// Such a trial has settings of its own. Were it to reach the real entry that starts the app, or the name for its
/// notifications, it would remove the person's.
pub struct Partly<Real> {
    pub pretended: std::sync::Arc<Pretended>,
    pub real: Real,
}

impl<Real: System> System for Partly<Real> {
    fn synapse_runs(&self) -> bool {
        self.pretended.synapse_runs() || self.real.synapse_runs()
    }

    fn razer_drivers(&self) -> Vec<String> {
        self.real.razer_drivers()
    }

    fn run_entry(&self) -> Option<String> {
        self.pretended.run_entry()
    }

    fn set_run_entry(&self, command: Option<&str>) -> Result<(), String> {
        self.pretended.set_run_entry(command)
    }

    fn notify(&self, title: &str, body: &str) {
        self.pretended.notify(title, body);
    }

    fn forget_notifier(&self) {
        self.pretended.forget_notifier();
    }

    /// As Windows has it, until it is changed here.
    fn pointer_precision(&self) -> bool {
        let pretended = self.pretended.state().precision;
        pretended.unwrap_or_else(|| self.real.pointer_precision())
    }

    fn set_pointer_precision(&self, on: bool) -> Result<(), String> {
        self.pretended.set_pointer_precision(on)
    }

    fn apps_use_light_theme(&self) -> bool {
        self.real.apps_use_light_theme()
    }

    fn taskbar_is_light(&self) -> bool {
        self.real.taskbar_is_light()
    }

    fn high_contrast(&self) -> Option<HighContrast> {
        self.pretended.high_contrast().or_else(|| self.real.high_contrast())
    }

    fn local_time(&self, at_ms: u64) -> (u8, u8, u8) {
        self.real.local_time(at_ms)
    }

    fn letter_at(&self, scan: u16) -> Option<char> {
        self.real.letter_at(scan)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    /// Stands where the real Windows stands, and only notes what reaches it: a test that fails here has changed nothing
    /// of the person's.
    #[derive(Default)]
    struct Noted {
        read: Mutex<Vec<&'static str>>,
        changed: Mutex<Vec<&'static str>>,
    }

    fn note(list: &Mutex<Vec<&'static str>>, what: &'static str) {
        list.lock().expect("not poisoned").push(what);
    }

    impl System for Arc<Noted> {
        fn synapse_runs(&self) -> bool {
            note(&self.read, "synapse");
            false
        }

        fn razer_drivers(&self) -> Vec<String> {
            note(&self.read, "drivers");
            vec!["RzReal".into()]
        }

        fn run_entry(&self) -> Option<String> {
            note(&self.read, "run entry");
            Some("the person's own".into())
        }

        fn set_run_entry(&self, _: Option<&str>) -> Result<(), String> {
            note(&self.changed, "run entry");
            Ok(())
        }

        fn notify(&self, _: &str, _: &str) {
            note(&self.changed, "notification");
        }

        fn forget_notifier(&self) {
            note(&self.changed, "notifier");
        }

        fn pointer_precision(&self) -> bool {
            note(&self.read, "precision");
            true
        }

        fn set_pointer_precision(&self, _: bool) -> Result<(), String> {
            note(&self.changed, "precision");
            Ok(())
        }

        fn apps_use_light_theme(&self) -> bool {
            note(&self.read, "apps");
            false
        }

        fn taskbar_is_light(&self) -> bool {
            note(&self.read, "taskbar");
            true
        }

        fn high_contrast(&self) -> Option<HighContrast> {
            note(&self.read, "contrast");
            None
        }

        fn local_time(&self, _: u64) -> (u8, u8, u8) {
            note(&self.read, "time");
            (14, 2, 0)
        }

        fn letter_at(&self, _: u16) -> Option<char> {
            note(&self.read, "letter");
            Some('\u{D6}')
        }
    }

    #[test]
    fn a_trial_with_the_real_mouse_changes_nothing_in_windows() {
        let real = Arc::new(Noted::default());
        let trial = Partly { pretended: Arc::default(), real: Arc::clone(&real) };

        assert_eq!(trial.run_entry(), None, "the person's own is not even seen");
        trial.set_run_entry(None).expect("taken");
        trial.set_run_entry(Some("trial --tray")).expect("taken");
        assert_eq!(trial.run_entry().as_deref(), Some("trial --tray"));
        trial.notify("Mouse battery low", "9% left");
        trial.forget_notifier();
        assert!(trial.pointer_precision(), "as Windows has it, until it is changed");
        trial.set_pointer_precision(false).expect("taken");
        assert!(!trial.pointer_precision(), "and from then on as it was changed");

        assert_eq!(*real.changed.lock().expect("not poisoned"), <[&str; 0]>::default());
        let asked = [
            "run entry removed",
            "run entry trial --tray",
            "notify Mouse battery low | 9% left",
            "notifier forgotten",
            "precision off",
        ];
        assert_eq!(trial.pretended.asked(), asked, "all of it is told");
    }

    #[test]
    fn a_trial_with_the_real_mouse_reads_what_windows_has() {
        let real = Arc::new(Noted::default());
        let trial = Partly { pretended: Arc::default(), real: Arc::clone(&real) };
        assert!(!trial.synapse_runs() && !trial.apps_use_light_theme() && trial.taskbar_is_light());
        assert_eq!((trial.razer_drivers(), trial.high_contrast()), (vec!["RzReal".to_owned()], None));
        assert_eq!((trial.local_time(0), trial.letter_at(0x27)), ((14, 2, 0), Some('\u{D6}')));
        let read = ["synapse", "apps", "taskbar", "drivers", "contrast", "time", "letter"];
        assert_eq!(*real.read.lock().expect("not poisoned"), read);
        trial.pretended.synapse(true);
        trial.pretended.contrast(true);
        assert!(trial.synapse_runs() && trial.high_contrast().is_some(), "but for what is pretended on top of it");
    }
}
