//! Installs, updates and removes the program as a person does, on the desktop that nobody sees.
//!
//!     cargo test -p myelin-app --features recorded --test setup -- <older setup> <newer setup> <what the newer one holds>
//!
//! `installer\test.ps1` makes both and starts this. They are setups for tests: made with `/DTest`, so that every name they
//! leave in Windows is another than that of the program somebody may have here, with `/DPrivileges=lowest`, and with a
//! program that has the recorded mouse. Before the first step and after the last one Windows is asked what it knows of
//! Myelin Mouse; both answers must be the same.

mod common;

use std::collections::BTreeSet;
use std::io::{BufRead as _, BufReader};
use std::os::windows::ffi::OsStrExt as _;
use std::os::windows::fs::OpenOptionsExt as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};
use std::{env, fs, thread};

use common::picture::Picture;
use common::{at, hidden, is_there, is_visible, marks, post, title, until_so, wide, windows_of, App, Home};
use windows::core::{BOOL, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateBitmap, CreateCompatibleDC, CreateFontW, DeleteDC, EnumFontFamiliesExW, RemoveFontResourceW, SelectObject,
    TextOutW, DEFAULT_CHARSET, ENUMLOGFONTEXW, FW_NORMAL, LOGFONTW, TEXTMETRICW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, FindWindowExW, GetClassNameW, WM_CLOSE, WM_LBUTTONDOWN, WM_LBUTTONUP,
};

/// The names that a setup made with `/DTest` uses.
const NAME: &str = "Myelin Mouse Test";
const KEY: &str = r"HKCU\Software\MyelinMouseTest";
const APP: &str = "{0378D754-7A5A-4B8A-937A-B41CF9139064}_is1";
const UNINSTALL: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall";
const RUN: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
const NOTIFIER: &str = r"HKCU\Software\Classes\AppUserModelId\Myelin.Mouse.Test";
const EXE: &str = "MyelinMouse.exe";
/// The font that `installer\\test.ps1` makes for them.
const FONT: &str = "Myelin Mouse Test";
const STYLES: [&str; 2] = ["Regular", "Bold"];
const FONTS: &str = r"HKCU\Software\Microsoft\Windows NT\CurrentVersion\Fonts";
const FONTS_OF_ALL: &str = r"HKLM\Software\Microsoft\Windows NT\CurrentVersion\Fonts";
/// Longer than a setup ever takes, also on a busy computer.
const LONG: Duration = Duration::from_secs(60);

#[allow(clippy::print_stdout)] // this program tells there what it has seen
fn say(line: &str) {
    println!("  ok  {line}");
}

fn main() {
    let words: Vec<PathBuf> = env::args().skip(1).map(PathBuf::from).collect();
    if words == [Path::new(WRITES)] {
        return write_with_the_font();
    }
    let [older, newer, source] = &words[..] else { panic!("setup <older setup> <newer setup> <folder of the newer>") };
    hidden();
    let before = known_to_windows();
    let home = Home::new();
    let its = Its { app: home.path().join("app"), home: Home::new(), temp: Home::new() };

    first_installation(&its, older);
    update_during_a_change(&its, newer, source);
    update_of_the_tray(&its, newer);
    held_by_somebody_else(&its, newer);
    removed_silently(&its);
    removed_but_for_the_settings(&its, newer);
    removed_with_everything(&its, newer);
    font_that_is_in_use(&its, newer);
    font_that_was_left_there(&its, newer, source);
    font_of_somebody_else(&its, newer);
    font_that_somebody_else_has_now(&its, newer);
    font_that_somebody_replaced(&its, newer);
    first_installation_that_fails(&its, newer);

    drop(its);
    drop(home);
    let after = known_to_windows();
    let left: Vec<_> = after.symmetric_difference(&before).collect();
    assert!(left.is_empty(), "Windows knows something else than before: {left:#?}");
    say("Windows knows what it knew before, and nothing more");
}

/// Everything of the person at this computer that names the program: registry, Start menu, desktop, data folders.
fn known_to_windows() -> BTreeSet<String> {
    let mut known = BTreeSet::new();
    // Where a program leaves something. To search all that a person has there would take minutes.
    for (key, whole) in [
        (r"HKCU\Software", false),
        (r"HKCU\Software\Classes", false),
        (r"HKCU\Software\Classes\Applications", false),
        (r"HKCU\Software\Classes\AppUserModelId", true),
        (r"HKCU\Software\Microsoft\Windows\CurrentVersion\App Paths", true),
        (FONTS, true),
        (FONTS_OF_ALL, true),
        (UNINSTALL, true),
        (RUN, true),
    ] {
        let words = ["query", key, "/s"];
        known.extend(reg(&words[..if whole { 3 } else { 2 }]).lines().map(str::to_owned));
    }
    for folder in [programs(), desktop(), data(), fonts(), env::temp_dir()] {
        for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
            let name = entry.path().display().to_string();
            if name.contains("Myelin") || name.ends_with(".myelin-font") {
                known.insert(name);
            }
        }
    }
    known
}

fn data() -> PathBuf {
    PathBuf::from(env::var_os("APPDATA").expect("APPDATA"))
}

fn programs() -> PathBuf {
    data().join(r"Microsoft\Windows\Start Menu\Programs")
}

fn desktop() -> PathBuf {
    let shell =
        reg(&["query", r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Shell Folders", "/v", "Desktop"]);
    PathBuf::from(shell.split("REG_SZ").nth(1).expect("the desktop's folder").trim())
}

fn reg(words: &[&str]) -> String {
    const NO_WINDOW: u32 = 0x0800_0000;
    use std::os::windows::process::CommandExt as _;
    let said = Command::new("reg.exe").args(words).creation_flags(NO_WINDOW).output().expect("reg.exe");
    String::from_utf8_lossy(&said.stdout).into_owned()
}

fn is_in_registry(key: &str, value: &str) -> bool {
    !reg(&["query", key, "/v", value]).trim().is_empty()
}

fn version() -> Option<String> {
    let said = reg(&["query", &format!(r"{UNINSTALL}\{APP}"), "/v", "DisplayVersion"]);
    said.split("REG_SZ").nth(1).map(|version| version.trim().to_owned())
}

/// What stands in a value that is a text.
fn text_in(key: &str, value: &str) -> Option<String> {
    let said = reg(&["query", key, "/v", value]);
    said.split("REG_SZ").nth(1).map(|text| text.trim().to_owned())
}

// --- The font

/// Where Windows keeps the fonts of one person.
fn fonts() -> PathBuf {
    PathBuf::from(env::var_os("LOCALAPPDATA").expect("LOCALAPPDATA")).join(r"Microsoft\Windows\Fonts")
}

fn font_file(style: &str) -> PathBuf {
    fonts().join(font_name(style))
}

fn font_name(style: &str) -> String {
    format!("MyelinMouseTest-{style}.ttf")
}

/// The file that Windows takes this style from at the next sign-in.
fn registered(style: &str) -> Option<String> {
    text_in(FONTS, &format!("{FONT} {style} (TrueType)"))
}

fn register(style: &str, file: &Path) {
    reg(&["add", FONTS, "/v", &format!("{FONT} {style} (TrueType)"), "/d", &file.display().to_string(), "/f"]);
    assert_eq!(registered(style), Some(file.display().to_string()));
}

fn unregister(style: &str) {
    reg(&["delete", FONTS, "/v", &format!("{FONT} {style} (TrueType)"), "/f"]);
    assert_eq!(registered(style), None);
}

/// The file that the setup wrote down as its own. What was in it follows after a bar.
fn noted(style: &str) -> Option<String> {
    let note = text_in(&format!(r"{KEY}\Fonts"), &format!("{FONT} {style}"))?;
    Some(note.split('|').next().unwrap_or_default().to_owned())
}

/// The styles that every program can write with now.
fn to_write_with() -> BTreeSet<String> {
    unsafe extern "system" fn each(font: *const LOGFONTW, _: *const TEXTMETRICW, _: u32, found: LPARAM) -> i32 {
        // SAFETY: Windows gives an ENUMLOGFONTEXW, whose first part is the LOGFONTW; the number is the address of the set
        // below, which lives until EnumFontFamiliesExW returns.
        let (font, found) = unsafe { (&*font.cast::<ENUMLOGFONTEXW>(), &mut *(found.0 as *mut BTreeSet<String>)) };
        let name = font.elfFullName.split(|&unit| unit == 0).next().unwrap_or_default();
        found.insert(String::from_utf16_lossy(name));
        1
    }
    let mut font = LOGFONTW::default();
    for (to, unit) in font.lfFaceName.iter_mut().zip(FONT.encode_utf16()) {
        *to = unit;
    }
    let mut found = BTreeSet::new();
    // SAFETY: what is given lives until the calls return.
    unsafe {
        let dc = CreateCompatibleDC(None);
        EnumFontFamiliesExW(dc, &font, Some(each), LPARAM(&raw mut found as isize), 0);
        let _ = DeleteDC(dc);
    }
    found
}

/// Windows has these styles from the setup, for now and for the next sign-in, and the setup knows that they are its own.
#[track_caller]
fn has_from_the_setup(styles: &[&str]) {
    for style in styles {
        let file = font_file(style);
        assert!(file.is_file(), "{style}");
        assert_eq!(registered(style), Some(file.display().to_string()), "{style} is registered");
        assert_eq!(noted(style), Some(file.display().to_string()), "{style} is noted");
        until_so("programs can write with it", || to_write_with().contains(&format!("{FONT} {style}")));
    }
}

/// Nothing of these styles is left, neither now nor for the next sign-in.
#[track_caller]
fn font_is_gone(styles: &[&str]) {
    for style in styles {
        waits("its file is gone", || !font_file(style).exists());
        waits("it is no longer registered", || registered(style).is_none());
        until_so("no program can write with it", || !to_write_with().contains(&format!("{FONT} {style}")));
    }
}

/// The word with which this program is another one: it writes with the font, and stays until it hears something.
const WRITES: &str = "writes with the font";

fn write_with_the_font() {
    let (family, text) = (wide(FONT), wide("Some words"));
    // SAFETY: the texts have a zero at their end and live until the calls return; what is made goes with this process.
    let written = unsafe {
        let dc = CreateCompatibleDC(None);
        SelectObject(dc, CreateBitmap(200, 50, 1, 32, None).into());
        let normal = FW_NORMAL.0 as i32;
        let font = CreateFontW(
            -24,
            0,
            0,
            0,
            normal,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            Default::default(),
            Default::default(),
            Default::default(),
            0,
            PCWSTR(family.as_ptr()),
        );
        SelectObject(dc, font.into());
        TextOutW(dc, 0, 0, &text[..text.len() - 1]).as_bool()
    };
    assert!(written, "nothing is written");
    say("written");
    let _ = std::io::stdin().read_line(&mut String::new());
}

/// Another program that has written with the font. Until it ends Windows keeps the file open: it can be moved, but not
/// deleted.
struct Writer(Child);

impl Writer {
    fn new() -> Self {
        let mut writer = Command::new(env::current_exe().expect("this program"));
        let mut writer = writer.arg(WRITES).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().expect("it starts");
        let mut line = String::new();
        BufReader::new(writer.stdout.take().expect("its words")).read_line(&mut line).expect("a line");
        assert!(line.contains("written"), "{line}");
        Self(writer)
    }
}

impl Drop for Writer {
    fn drop(&mut self) {
        drop(self.0.stdin.take());
        let _ = self.0.wait();
    }
}

/// The installed program, and the data folder that it is started with. Whatever is left of it goes with this, also after
/// a failure in the middle.
struct Its {
    app: PathBuf,
    home: Home,
    /// Where the setup and the removal put what they need for a while.
    temp: Home,
}

impl Its {
    fn exe(&self) -> PathBuf {
        self.app.join(EXE)
    }

    /// Of the person at this computer, but under the name of the test.
    fn settings() -> PathBuf {
        data().join(NAME)
    }

    fn shortcut() -> PathBuf {
        programs().join(format!("{NAME}.lnk"))
    }

    /// Starts the installed program, once it was seen that it cannot reach a real mouse. Its file is not held: the setup
    /// is to replace it.
    fn start(&self, words: &[&str]) -> Child {
        drop(marks::recorded(&self.exe()).unwrap_or_else(|why| panic!("{why}")));
        self.around(Command::new(self.exe()).args(words)).spawn().expect("the program starts")
    }

    /// The setup gives its surroundings to the program that it starts.
    fn around<'a>(&self, command: &'a mut Command) -> &'a mut Command {
        command
            .env("MYELIN_RECORDED", "light apps off;")
            .env("APPDATA", self.home.path())
            .env("TEMP", self.temp.path())
            .env("TMP", self.temp.path())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
    }

    fn setup(&self, file: &Path, words: &[&str]) -> Child {
        let folder = format!("/DIR={}", self.app.display());
        self.around(Command::new(file).arg(folder).arg("/NORESTART").args(words)).spawn().expect("the setup starts")
    }

    fn remove(&self, words: &[&str]) -> Child {
        self.around(Command::new(self.app.join("unins000.exe")).arg("/NORESTART").args(words))
            .spawn()
            .expect("it starts")
    }

    /// The files of the program, with what is in them. What the setup needs for removing it is left out.
    fn files(&self) -> BTreeSet<(PathBuf, Vec<u8>)> {
        files_in(&self.app).into_iter().filter(|(name, _)| !name.to_string_lossy().starts_with("unins")).collect()
    }

    /// The removal goes on in a copy of itself, so its first process says nothing about the end.
    fn is_gone(&self) -> bool {
        !self.app.exists() && version().is_none()
    }

    #[track_caller]
    fn install_silently(&self, setup: &Path) {
        assert_eq!(ends("the setup", self.setup(setup, &["/VERYSILENT", "/SUPPRESSMSGBOXES"])), 0);
    }

    #[track_caller]
    fn remove_silently(&self) {
        ends("the removal", self.remove(&["/VERYSILENT", "/SUPPRESSMSGBOXES"]));
        waits("it is removed", || self.is_gone());
        waits("nothing of its own is left in the registry", || reg(&["query", KEY]).trim().is_empty());
    }

    /// The fonts that a removal could only move.
    fn moved_aside(&self) -> Vec<PathBuf> {
        let entries = fs::read_dir(self.temp.path()).expect("the folder").flatten();
        entries.map(|entry| entry.path()).filter(|path| path.to_string_lossy().ends_with(".myelin-font")).collect()
    }
}

impl Drop for Its {
    fn drop(&mut self) {
        for process in in_the_tray() {
            let _ = Command::new("taskkill.exe").args(["/F", "/PID", &process.to_string()]).output();
        }
        if self.app.join("unins000.exe").is_file() {
            let _ = self.remove(&["/VERYSILENT", "/SUPPRESSMSGBOXES"]).wait();
            let end = Instant::now() + LONG;
            while !self.is_gone() && Instant::now() < end {
                thread::sleep(Duration::from_millis(50));
            }
        }
        let _ = fs::remove_dir_all(Self::settings());
        for style in STYLES {
            let file: Vec<u16> = font_file(style).as_os_str().encode_wide().chain([0]).collect();
            // SAFETY: the name has a zero at its end and lives until the call returns.
            while unsafe { RemoveFontResourceW(PCWSTR(file.as_ptr())) }.as_bool() {}
            reg(&["delete", FONTS, "/v", &format!("{FONT} {style} (TrueType)"), "/f"]);
            let _ = fs::remove_file(font_file(style));
        }
        reg(&["delete", KEY, "/f"]);
        for words in [&["delete", RUN, "/v", NAME, "/f"][..], &["delete", NOTIFIER, "/f"]] {
            reg(words);
        }
    }
}

fn files_in(folder: &Path) -> BTreeSet<(PathBuf, Vec<u8>)> {
    fn add(root: &Path, folder: &Path, found: &mut BTreeSet<(PathBuf, Vec<u8>)>) {
        for entry in fs::read_dir(folder).unwrap_or_else(|e| panic!("{}: {e}", folder.display())) {
            let path = entry.expect("a file").path();
            if path.is_dir() {
                add(root, &path, found);
            } else {
                let name = path.strip_prefix(root).expect("below it").to_owned();
                found.insert((name, fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))));
            }
        }
    }
    let mut found = BTreeSet::new();
    add(folder, folder, &mut found);
    found
}

#[track_caller]
fn waits(what: &str, test: impl Fn() -> bool) {
    let end = Instant::now() + LONG;
    while !test() {
        assert!(Instant::now() < end, "waited in vain: {what}");
        thread::sleep(Duration::from_millis(20));
    }
}

#[track_caller]
fn ends(what: &str, mut process: Child) -> i32 {
    let end = Instant::now() + LONG;
    loop {
        if let Some(status) = process.try_wait().expect("the process") {
            return status.code().unwrap_or(-1);
        }
        assert!(Instant::now() < end, "it does not end: {what}");
        thread::sleep(Duration::from_millis(20));
    }
}

fn of_class(class: &str) -> Vec<HWND> {
    let (class, mut found) = (wide(class), Vec::new());
    let mut last = None;
    // SAFETY: the text has a zero at its end and lives until the calls return.
    while let Ok(window) = unsafe { FindWindowExW(None, last, PCWSTR(class.as_ptr()), None) } {
        found.push(window);
        last = Some(window);
    }
    found
}

/// The processes of the program on this desktop, with a window or without.
fn in_the_tray() -> Vec<u32> {
    let process = |window: HWND| {
        let mut process = 0;
        // SAFETY: the number lives here.
        unsafe { windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId(window, Some(&mut process)) };
        process
    };
    of_class("MyelinMouseHidden").into_iter().map(process).collect()
}

/// For each of them, whether it shows its window.
fn with_a_window() -> Vec<bool> {
    let shows = |process| windows_of(process, "MyelinMouse").into_iter().any(is_visible);
    in_the_tray().into_iter().map(shows).collect()
}

/// A window of the setup or a question, with what is in it.
struct Open(HWND);

impl Open {
    /// The one of this class that is there or comes.
    #[track_caller]
    fn wait(class: &str) -> Self {
        waits(class, || of_class(class).into_iter().any(is_visible));
        Self(of_class(class).into_iter().find(|&window| is_visible(window)).expect("just seen"))
    }

    fn inside(&self) -> Vec<(HWND, String, String)> {
        unsafe extern "system" fn each(window: HWND, found: LPARAM) -> BOOL {
            // SAFETY: the number is the address of the list below, which lives until EnumChildWindows returns.
            unsafe { (*(found.0 as *mut Vec<HWND>)).push(window) };
            true.into()
        }
        let mut found: Vec<HWND> = Vec::new();
        // SAFETY: as said in `each`.
        let _ = unsafe { EnumChildWindows(Some(self.0), Some(each), LPARAM(&raw mut found as isize)) };
        let class = |window| {
            let mut class = [0u16; 60];
            // SAFETY: the buffer lives here.
            let long = unsafe { GetClassNameW(window, &mut class) };
            String::from_utf16_lossy(&class[..long as usize])
        };
        let seen = found.into_iter().filter(|&window| is_visible(window));
        seen.map(|window| (window, class(window), title(window).replace('&', ""))).collect()
    }

    fn says(&self, text: &str) -> bool {
        self.inside().iter().any(|(_, _, said)| said.contains(text))
    }

    fn buttons(&self) -> Vec<String> {
        let inside = self.inside().into_iter();
        inside
            .filter(|(_, class, name)| class.ends_with("Button") && !name.is_empty())
            .map(|(_, _, name)| name)
            .collect()
    }

    #[track_caller]
    fn press(&self, button: &str) {
        let inside = self.inside();
        let found = inside.iter().find(|(_, class, name)| class.ends_with("Button") && name == button);
        let (window, ..) = found.unwrap_or_else(|| panic!("no button {button:?} in {inside:#?}"));
        for (message, held) in [(WM_LBUTTONDOWN, 1), (WM_LBUTTONUP, 0)] {
            post(*window, message, held, at(5, 5));
        }
    }

    /// Goes on when the window says this.
    #[track_caller]
    fn comes_to(&self, text: &str) {
        let end = Instant::now() + LONG;
        while !self.says(text) {
            assert!(Instant::now() < end, "it never says {text:?}: {:#?}", self.inside());
            thread::sleep(Duration::from_millis(20));
        }
        self.keep(text);
    }

    /// A picture of it, where somebody wants to look at them.
    fn keep(&self, name: &str) {
        if env::var_os("MYELIN_PICTURES").is_some() {
            // Its controls come one after the other.
            thread::sleep(Duration::from_millis(500));
            static NEXT: AtomicU32 = AtomicU32::new(1);
            let number = NEXT.fetch_add(1, Ordering::Relaxed);
            Picture::of(self.0, true).keep(&format!("setup {number} {name}"));
        }
    }

    #[track_caller]
    fn closes(&self) {
        waits("the window closes", || !is_there(self.0) || !is_visible(self.0));
    }
}

/// It asks for the place and for the icon on the desktop, and for nothing else.
fn first_installation(its: &Its, older: &Path) {
    let setup = its.setup(older, &[]);
    let wizard = Open::wait("TWizardForm");
    wizard.comes_to("Select Destination Location");
    wizard.press("Next");
    wizard.comes_to("Select Additional Tasks");
    wizard.press("Next");
    wizard.comes_to("Ready to Install");
    assert!(!its.app.exists(), "nothing is done before the last page");
    wizard.press("Install");
    wizard.comes_to("Completing the");
    // What can be ticked there has no window of its own.
    let offers = wizard.inside().iter().any(|(_, class, _)| class == "TNewCheckListBox");
    assert!(offers, "whether to open it now: {:#?}", wizard.inside());
    wizard.press("Finish");
    assert_eq!(ends("the setup", setup), 0);
    assert_eq!(version().as_deref(), Some("0.9.0"));
    has_from_the_setup(&STYLES);
    assert!(its.exe().is_file() && Its::shortcut().is_file(), "the program and its entry in the Start menu");
    assert!(!desktop().join(format!("{NAME}.lnk")).exists(), "no icon that nobody asked for");
    assert!(in_the_tray().is_empty(), "it starts only when it is asked to");
    say("the first installation asks for the place and the icon on the desktop, and for nothing else");
}

/// The setup waits for the change to the mouse, replaces the program, and brings it back.
fn update_during_a_change(its: &Its, newer: &Path, source: &Path) {
    let written = || STYLES.map(|style| fs::metadata(font_file(style)).and_then(|file| file.modified()).expect("it"));
    let before = written();
    its.home.remember("keep_in_tray = yes\r\n");
    let mut app = App::of(its.start(&["--quiet"]));
    until_so("the mouse is read", || app.is_read());
    app.go_to("Lighting");
    app.steer("stop at write");
    app.group("Effect").choice("Wave").click_though_grey();
    app.steer("stopped");

    let setup = its.setup(newer, &[]);
    let wizard = Open::wait("TWizardForm");
    wizard.comes_to("Ready to update");
    assert!(wizard.says("From version 0.9.0 to 1.0.0."), "{:#?}", wizard.inside());
    assert!(wizard.buttons().contains(&"Update".to_owned()) && !wizard.buttons().contains(&"Next".to_owned()));
    let go = app.steering();
    wizard.press("Update");
    thread::sleep(Duration::from_millis(2500));
    assert!(!app.has_ended(), "it finishes the change that has begun");
    assert!(!its.app.join("newer.txt").exists(), "and nothing is replaced meanwhile");
    go("go");
    until_so("the program ends", || app.has_ended());
    wizard.comes_to("Completing the");
    assert_eq!(app.process.wait().expect("ended").code(), Some(0), "it ended by itself");
    wizard.press("Finish");
    assert_eq!(ends("the setup", setup), 0);
    assert_eq!(version().as_deref(), Some("1.0.0"));
    assert!(its.files() == files_in(source), "exactly the files of the newer one are there");
    has_from_the_setup(&STYLES);
    assert_eq!(written(), before, "the font stays as it is");
    say("an update asks nothing, names both versions, and waits for a change to the mouse that has begun");

    until_so("its window is back", || with_a_window() == [true]);
    say("the program that was open has its window again");
}

/// Beside the clock the program has no window, and must not come with one from an update.
fn update_of_the_tray(its: &Its, newer: &Path) {
    for process in in_the_tray() {
        for window in windows_of(process, "MyelinMouse").into_iter().filter(|&window| is_visible(window)) {
            post(window, WM_CLOSE, 0, 0);
        }
    }
    until_so("only its icon is left", || with_a_window() == [false]);
    let before = in_the_tray();
    assert_eq!(ends("the setup", its.setup(newer, &["/VERYSILENT", "/SUPPRESSMSGBOXES"])), 0);
    until_so("it is back", || with_a_window().len() == 1);
    assert_ne!(in_the_tray(), before, "it was closed for the update");
    // A window would come within this time.
    thread::sleep(Duration::from_millis(1500));
    assert_eq!(with_a_window(), [false]);
    say("the program that was in the tray is there again, without a window");
}

/// As when somebody else is signed in and has it open there: nobody can close it, so nothing is touched.
fn held_by_somebody_else(its: &Its, newer: &Path) {
    let before = its.files();
    assert_eq!(with_a_window(), [false]);
    const ONLY_READ: u32 = 1;
    let held = fs::OpenOptions::new().read(true).share_mode(ONLY_READ).open(its.app.join(EXE));
    // It runs, so Windows holds it as well.
    let held = held.expect("its file");
    assert_ne!(ends("the setup", its.setup(newer, &["/VERYSILENT", "/SUPPRESSMSGBOXES"])), 0, "it says that it failed");
    assert!(its.files() == before && version().as_deref() == Some("1.0.0"));
    until_so("it is open here again", || with_a_window() == [false]);
    ends("the removal", its.remove(&["/VERYSILENT", "/SUPPRESSMSGBOXES"]));
    // Its second process needs a moment to come to its end, or to begin what it must not.
    thread::sleep(Duration::from_secs(3));
    assert!(its.files() == before && version().is_some() && Its::shortcut().is_file(), "nothing is removed either");
    has_from_the_setup(&STYLES);
    drop(held);
    say("while somebody else has it open an update and a removal change nothing");
}

/// What the program leaves in Windows while it is used. The one that starts with Windows may be another copy.
fn used(starts: &Path) {
    fs::create_dir_all(Its::settings().join("backups")).expect("its settings");
    fs::write(Its::settings().join("settings.ini"), "keep_in_tray = yes\r\n").expect("its settings");
    let command = format!("\"{}\" --tray", starts.display());
    reg(&["add", RUN, "/v", NAME, "/d", &command, "/f"]);
    reg(&["add", NOTIFIER, "/v", "DisplayName", "/d", NAME, "/f"]);
    assert!(is_in_registry(RUN, NAME) && is_in_registry(NOTIFIER, "DisplayName"));
}

/// Without windows it asks nothing, keeps what is the person's, and closes the program in the tray.
fn removed_silently(its: &Its) {
    used(&its.exe());
    if in_the_tray().is_empty() {
        drop(its.start(&["--tray"]));
    }
    until_so("it is in the tray", || in_the_tray().len() == 1);
    ends("the removal", its.remove(&["/VERYSILENT", "/SUPPRESSMSGBOXES"]));
    waits("it is removed", || its.is_gone());
    assert!(in_the_tray().is_empty(), "the program was closed");
    assert!(Its::settings().join("settings.ini").is_file(), "the settings are kept");
    assert!(!is_in_registry(RUN, NAME) && !is_in_registry(NOTIFIER, "DisplayName"));
    assert!(!Its::shortcut().exists() && reg(&["query", KEY]).trim().is_empty());
    font_is_gone(&STYLES);
    say("a silent removal closes the program, keeps the settings, and takes everything else");
}

/// The question that follows the first one, when there are settings.
fn asked_about_the_settings() -> Open {
    let end = Instant::now() + LONG;
    loop {
        let open = Open::wait("#32770");
        if open.buttons() == ["Keep", "Delete"] {
            break open;
        }
        assert!(Instant::now() < end, "it never asks for the settings: {:#?}", open.inside());
        thread::sleep(Duration::from_millis(20));
    }
}

/// Who answers that the settings stay finds every file of them as it was.
fn removed_but_for_the_settings(its: &Its, newer: &Path) {
    assert_eq!(ends("the setup", its.setup(newer, &["/VERYSILENT", "/SUPPRESSMSGBOXES"])), 0);
    used(&its.exe());
    fs::write(Its::settings().join("backups").join("one.json"), "{}").expect("a backup");
    let before = files_in(&Its::settings());
    drop(its.remove(&[]));
    Open::wait("#32770").press("Yes");
    asked_about_the_settings().press("Keep");
    waits("it is removed", || its.is_gone());
    let done = Open::wait("#32770");
    done.press("OK");
    done.closes();
    assert!(files_in(&Its::settings()) == before, "the settings and the backups are kept");
    assert!(!is_in_registry(RUN, NAME) && !is_in_registry(NOTIFIER, "DisplayName"));
    assert!(!Its::shortcut().exists() && reg(&["query", KEY]).trim().is_empty());
    say("a removal that is told to keep the settings keeps every file of them, and takes everything else");
}

/// It asks before it takes the settings, and leaves an entry that starts another copy.
fn removed_with_everything(its: &Its, newer: &Path) {
    assert_eq!(ends("the setup", its.setup(newer, &["/VERYSILENT", "/SUPPRESSMSGBOXES"])), 0);
    let other = Path::new(r"C:\Built by somebody\MyelinMouse.exe");
    used(other);
    drop(its.start(&["--tray"]));
    until_so("it is in the tray", || in_the_tray().len() == 1);

    drop(its.remove(&[]));
    let sure = Open::wait("#32770");
    assert!(sure.says("Are you sure"), "{:#?}", sure.inside());
    sure.keep("removing");
    sure.press("No");
    sure.closes();
    assert_eq!(in_the_tray().len(), 1, "who stays with it finds it as it was");

    drop(its.remove(&[]));
    Open::wait("#32770").press("Yes");
    let settings = asked_about_the_settings();
    assert!(in_the_tray().is_empty(), "the program was closed before");
    assert!(Its::settings().is_dir(), "nothing is taken before the answer");
    settings.keep("removing the settings");
    settings.press("Delete");
    waits("it is removed", || its.is_gone());
    let done = Open::wait("#32770");
    done.keep("removed");
    done.press("OK");
    done.closes();
    assert!(!Its::settings().exists() && !Its::shortcut().exists() && !is_in_registry(NOTIFIER, "DisplayName"));
    assert!(is_in_registry(RUN, NAME), "this entry starts another copy");
    say("a removal asks before it takes the settings, and leaves another copy alone");
}

/// The name of a font has to be free again at once, whoever still uses it.
fn font_that_is_in_use(its: &Its, newer: &Path) {
    its.install_silently(newer);
    has_from_the_setup(&STYLES);
    let writer = Writer::new();
    its.remove_silently();
    font_is_gone(&STYLES);
    waits("the one in use was moved", || its.moved_aside().len() == 1);

    its.install_silently(newer);
    has_from_the_setup(&STYLES);
    its.remove_silently();
    font_is_gone(&STYLES);
    drop(writer);
    say("a font that another program uses is moved, and its name is free again at once");
}

/// The file of the font is still in its place, but Windows does not know it any more.
fn font_that_was_left_there(its: &Its, newer: &Path, source: &Path) {
    let [regular, bold] = STYLES.map(font_file);
    fs::copy(source.join("fonts").join(font_name("Regular")), &regular).expect("left there");
    fs::write(&bold, "of somebody else").expect("another file");
    its.install_silently(newer);
    has_from_the_setup(&["Regular"]);
    assert_eq!((registered("Bold"), noted("Bold")), (None, None), "a file of somebody else is not made a font");
    its.remove_silently();
    font_is_gone(&["Regular"]);
    assert_eq!(fs::read(&bold).expect("it is there"), b"of somebody else");
    fs::remove_file(bold).expect("it goes");
    say("a font that was left in its place is taken up again, and a file of somebody else is not");
}

/// A style that was there before stays as it is, and the other one comes and goes.
fn font_of_somebody_else(its: &Its, newer: &Path) {
    let file = its.home.path().join("theirs.ttf");
    fs::write(&file, "theirs").expect("their file");
    register("Regular", &file);
    let as_it_was = |when: &str| {
        assert_eq!(registered("Regular"), Some(file.display().to_string()), "{when}");
        assert!(fs::read(&file).expect("it is there") == b"theirs" && !font_file("Regular").exists(), "{when}");
    };
    its.install_silently(newer);
    as_it_was("installed");
    assert_eq!(noted("Regular"), None);
    has_from_the_setup(&["Bold"]);
    its.install_silently(newer);
    as_it_was("updated");
    has_from_the_setup(&["Bold"]);
    its.remove_silently();
    font_is_gone(&["Bold"]);
    as_it_was("removed");
    unregister("Regular");
    say("a font that was there before stays, also when the program goes");
}

/// Somebody puts a font of the same name into Windows after the setup did, in a file of their own.
fn font_that_somebody_else_has_now(its: &Its, newer: &Path) {
    its.install_silently(newer);
    has_from_the_setup(&STYLES);
    let file = its.home.path().join("theirs.ttf");
    register("Regular", &file);
    its.remove_silently();
    font_is_gone(&["Bold"]);
    waits("our file is gone", || !font_file("Regular").exists());
    assert_eq!(registered("Regular"), Some(file.display().to_string()), "it names their file");
    unregister("Regular");
    say("a font that somebody else put there since then stays as well");
}

/// Somebody puts another version of the font there, in the same file.
fn font_that_somebody_replaced(its: &Its, newer: &Path) {
    its.install_silently(newer);
    has_from_the_setup(&STYLES);
    let file = font_file("Regular");
    fs::remove_file(&file).expect("the old one goes");
    fs::write(&file, "a later version").expect("the new one comes");
    its.remove_silently();
    font_is_gone(&["Bold"]);
    assert_eq!(fs::read(&file).ok().as_deref(), Some(&b"a later version"[..]), "their file");
    assert_eq!(registered("Regular"), Some(file.display().to_string()), "and its entry");
    unregister("Regular");
    fs::remove_file(file).expect("it goes");
    say("a font that somebody replaced by another version stays");
}

/// Something is in the way of the second style, when the first one is in Windows already. Nothing may stay of what was
/// begun.
fn first_installation_that_fails(its: &Its, newer: &Path) {
    let in_the_way = font_file("Bold");
    fs::create_dir(&in_the_way).expect("a folder in its place");
    let code = ends("the setup", its.setup(newer, &["/VERYSILENT", "/SUPPRESSMSGBOXES"]));
    fs::remove_dir(&in_the_way).expect("it goes");
    assert_ne!(code, 0, "it says that it failed");
    assert!(its.is_gone(), "nothing is installed");
    font_is_gone(&STYLES);
    assert_eq!(reg(&["query", KEY, "/s"]).trim(), "", "and nothing noted");
    say("a first installation that fails leaves nothing, no font either");
}
