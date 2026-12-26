//! The real Windows. Nothing here needs administrator rights, and nothing of Razer's is changed.

use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, FILETIME};
use windows_sys::Win32::Graphics::Gdi::{GetSysColor, COLOR_WINDOW, COLOR_WINDOWTEXT};
use windows_sys::Win32::Storage::FileSystem::FileTimeToLocalFileTime;
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegDeleteKeyValueW, RegDeleteTreeW, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW, RegSetKeyValueW, HKEY,
    HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, REG_SZ, RRF_RT_REG_DWORD, RRF_RT_REG_SZ,
};
use windows_sys::Win32::System::Services::{
    CloseServiceHandle, OpenSCManagerW, OpenServiceW, QueryServiceStatus, SC_MANAGER_CONNECT, SERVICE_QUERY_STATUS,
    SERVICE_RUNNING, SERVICE_STATUS,
};
use windows_sys::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyboardLayout, MapVirtualKeyExW, ToUnicodeEx, HKL, MAPVK_VSC_TO_VK_EX, VK_SHIFT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    SystemParametersInfoW, SPIF_SENDCHANGE, SPIF_UPDATEINIFILE, SPI_GETHIGHCONTRAST, SPI_GETMOUSE, SPI_SETMOUSE,
};

use super::{precision_values, synapse, time_of_day, toast, HighContrast, System, APP_ID, APP_NAME};

pub struct Windows;

impl System for Windows {
    fn synapse_runs(&self) -> bool {
        synapse::running()
    }

    fn razer_drivers(&self) -> Vec<String> {
        razer_drivers()
    }

    fn run_entry(&self) -> Option<String> {
        run_entry()
    }

    fn set_run_entry(&self, command: Option<&str>) -> Result<(), String> {
        set_run_entry(command)
    }

    fn notify(&self, title: &str, body: &str) {
        let (title, body) = (title.to_owned(), body.to_owned());
        // Windows' notification service may be slow to answer, or be switched off; the window does not wait for it.
        std::thread::spawn(move || {
            name_notifier();
            let _ = toast::show(APP_ID, &title, &body);
        });
    }

    fn forget_notifier(&self) {
        forget_notifier();
    }

    fn pointer_precision(&self) -> bool {
        pointer_precision()
    }

    fn set_pointer_precision(&self, on: bool) -> Result<(), String> {
        set_pointer_precision(on)
    }

    fn apps_use_light_theme(&self) -> bool {
        theme("AppsUseLightTheme").is_none_or(|light| light != 0)
    }

    fn taskbar_is_light(&self) -> bool {
        theme("SystemUsesLightTheme") == Some(1)
    }

    fn high_contrast(&self) -> Option<HighContrast> {
        high_contrast()
    }

    fn local_time(&self, at_ms: u64) -> (u8, u8, u8) {
        local_time(at_ms)
    }

    fn letter_at(&self, scan: u16) -> Option<char> {
        // SAFETY: takes a thread's id, 0 for this one, and only reads its layout.
        letter_in(unsafe { GetKeyboardLayout(0) }, scan)
    }
}

const PERSONALIZE: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// One of the numbers Windows keeps of its light and dark themes.
fn theme(name: &str) -> Option<u32> {
    number(PERSONALIZE, name)
}

/// A number in the person's registry.
fn number(key: &str, name: &str) -> Option<u32> {
    let (key, name) = (wide(key), wide(name));
    let mut value: u32 = 0;
    let mut size = std::mem::size_of::<u32>() as u32;
    // SAFETY: the strings are NUL-terminated and outlive the call; the buffer is a u32 and its size is given.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            std::ptr::from_mut(&mut value).cast(),
            &mut size,
        )
    };
    (status == ERROR_SUCCESS).then_some(value)
}

/// The two colours of Windows' high contrast mode, the background's and the text's; None while the mode is off.
fn high_contrast() -> Option<HighContrast> {
    let size = std::mem::size_of::<HIGHCONTRASTW>() as u32;
    // SAFETY: a plain struct whose size is set before the call, as the API requires; the call only fills it.
    let on = unsafe {
        let mut mode: HIGHCONTRASTW = std::mem::zeroed();
        mode.cbSize = size;
        SystemParametersInfoW(SPI_GETHIGHCONTRAST, size, std::ptr::from_mut(&mut mode).cast(), 0) != 0
            && mode.dwFlags & HCF_HIGHCONTRASTON != 0
    };
    // SAFETY: takes a colour's number and only reads it.
    on.then(|| unsafe {
        HighContrast { background: rgb(GetSysColor(COLOR_WINDOW)), text: rgb(GetSysColor(COLOR_WINDOWTEXT)) }
    })
}

/// Windows' `0x00BBGGRR` as red, green, blue.
const fn rgb(colour: u32) -> [u8; 3] {
    let [r, g, b, _] = colour.to_le_bytes();
    [r, g, b]
}

fn local_time(at_ms: u64) -> (u8, u8, u8) {
    // Windows counts in 100 ns from the start of 1601; both begin at midnight.
    const UNTIL_1970: u64 = 116_444_736_000_000_000;
    let ticks = at_ms.saturating_mul(10_000).saturating_add(UNTIL_1970);
    let utc = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
    let mut local = utc;
    // SAFETY: reads the one time and fills the other, which are not the same. Refused, it leaves UTC there.
    unsafe { FileTimeToLocalFileTime(&utc, &mut local) };
    time_of_day((u64::from(local.dwHighDateTime) << 32 | u64::from(local.dwLowDateTime)) / 10_000)
}

/// What stands on the key at this place in a layout. The layout itself says which capital a letter has: on a Turkish
/// keyboard those of `ı` and `i` are `I` and `İ`, whatever language Windows speaks.
fn letter_in(layout: HKL, scan: u16) -> Option<char> {
    let alone = typed(layout, scan, false)?;
    let capital = typed(layout, scan, true).filter(|c| c.is_alphabetic());
    Some(capital.filter(|_| alone.is_alphabetic()).unwrap_or(alone))
}

/// The one character that a key types, alone or with Shift; of a dead key, the accent it waits with.
fn typed(layout: HKL, scan: u16, shift: bool) -> Option<char> {
    /// Leaves the keyboard as it is: without it, a dead key asked for here would change the next letter really typed.
    const CHANGE_NOTHING: u32 = 1 << 2;
    const DOWN: u8 = 0x80;
    let mut keys = [0u8; 256];
    if shift {
        keys[usize::from(VK_SHIFT)] = DOWN;
    }
    let mut text = [0u16; 8];
    // SAFETY: the 256 states and the buffer outlive the call, and the buffer's length is given.
    let length = unsafe {
        let key = MapVirtualKeyExW(u32::from(scan), MAPVK_VSC_TO_VK_EX, layout);
        let (state, room) = (keys.as_ptr(), text.len() as i32);
        // Without the mark of an extended key, whose highest bit would mean that the key goes up.
        ToUnicodeEx(key, u32::from(scan & 0xFF), state, text.as_mut_ptr(), room, CHANGE_NOTHING, layout)
    };
    let length = if length < 0 { 1 } else { length as usize };
    let mut typed = char::decode_utf16(text.iter().copied().take(length));
    let one = typed.next()?.ok()?;
    (typed.next().is_none() && !one.is_control() && !one.is_whitespace()).then_some(one)
}

fn pointer_precision() -> bool {
    // Two thresholds, then the acceleration: 0 while it is off.
    let mut values = [0i32; 3];
    // SAFETY: the call fills the three integers it is given, and nothing else.
    unsafe { SystemParametersInfoW(SPI_GETMOUSE, 0, values.as_mut_ptr().cast(), 0) != 0 && values[2] != 0 }
}

fn set_pointer_precision(on: bool) -> Result<(), String> {
    let mut values = precision_values(on);
    // SAFETY: the call reads the three integers it is given.
    let set = unsafe {
        SystemParametersInfoW(SPI_SETMOUSE, 0, values.as_mut_ptr().cast(), SPIF_UPDATEINIFILE | SPIF_SENDCHANGE)
    };
    if set == 0 {
        return Err(std::io::Error::last_os_error().to_string());
    }
    Ok(())
}

/// Razer's kernel drivers in use on this computer: the services whose name begins with "Rz", whose type is a kernel
/// driver (1), and that run now, sorted. A driver whose package was removed leaves its service entry behind, stopped
/// and attached to nothing (DISCOVERY.md), so an entry alone does not count. Only read; Myelin Mouse never
/// changes them.
fn razer_drivers() -> Vec<String> {
    let services = wide(r"SYSTEM\CurrentControlSet\Services");
    let type_name = wide("Type");
    let mut drivers = Vec::new();
    let mut key: HKEY = std::ptr::null_mut();
    // SAFETY: the key is opened for reading and closed below; every buffer's size is given; the strings are
    // NUL-terminated and outlive the calls.
    unsafe {
        if RegOpenKeyExW(HKEY_LOCAL_MACHINE, services.as_ptr(), 0, KEY_READ, &mut key) != ERROR_SUCCESS {
            return drivers;
        }
        let mut index = 0;
        loop {
            let mut name = [0u16; 256];
            let mut length = name.len() as u32;
            let status = RegEnumKeyExW(
                key,
                index,
                name.as_mut_ptr(),
                &mut length,
                std::ptr::null(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            );
            if status != ERROR_SUCCESS {
                break;
            }
            index += 1;
            let text = String::from_utf16_lossy(&name[..length as usize]);
            if !text.get(..2).is_some_and(|p| p.eq_ignore_ascii_case("rz")) {
                continue;
            }
            let mut kind: u32 = 0;
            let mut size = std::mem::size_of::<u32>() as u32;
            let mut sub: Vec<u16> = name[..length as usize].to_vec();
            sub.push(0);
            let read = RegGetValueW(
                key,
                sub.as_ptr(),
                type_name.as_ptr(),
                RRF_RT_REG_DWORD,
                std::ptr::null_mut(),
                std::ptr::from_mut(&mut kind).cast(),
                &mut size,
            );
            if read == ERROR_SUCCESS && kind == 1 && running(&sub) {
                drivers.push(text);
            }
        }
        RegCloseKey(key);
    }
    drivers.sort();
    drivers
}

/// Whether the service named (NUL-terminated) runs now, as the service manager says.
fn running(name: &[u16]) -> bool {
    // SAFETY: the name is NUL-terminated and outlives the calls; every handle opened is closed; the status is a plain
    // struct the call fills.
    unsafe {
        let manager = OpenSCManagerW(std::ptr::null(), std::ptr::null(), SC_MANAGER_CONNECT);
        if manager.is_null() {
            return false;
        }
        let service = OpenServiceW(manager, name.as_ptr(), SERVICE_QUERY_STATUS);
        let mut status: SERVICE_STATUS = std::mem::zeroed();
        let runs = !service.is_null()
            && QueryServiceStatus(service, &mut status) != 0
            && status.dwCurrentState == SERVICE_RUNNING;
        if !service.is_null() {
            CloseServiceHandle(service);
        }
        CloseServiceHandle(manager);
        runs
    }
}

/// The key under which Windows keeps the name of a program that sends notifications.
fn notifier_key() -> Vec<u16> {
    wide(&format!(r"Software\Classes\AppUserModelId\{APP_ID}"))
}

/// Gives Windows the name to show on the app's notifications, which it otherwise signs with the bare id. An entry in the
/// Start menu says it as well, but a program that somebody built has none.
fn name_notifier() {
    let (key, value, data) = (notifier_key(), wide("DisplayName"), wide(APP_NAME));
    // SAFETY: the strings are NUL-terminated and outlive the call; the data's size in bytes includes its NUL.
    unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            value.as_ptr(),
            REG_SZ,
            data.as_ptr().cast(),
            (data.len() * 2) as u32,
        );
    }
}

/// Removes what [`name_notifier`] wrote.
fn forget_notifier() {
    let key = notifier_key();
    // SAFETY: the string is NUL-terminated and outlives the call.
    unsafe {
        RegDeleteTreeW(HKEY_CURRENT_USER, key.as_ptr());
    }
}

/// What the Run key holds for Myelin Mouse, if anything.
fn run_entry() -> Option<String> {
    text(RUN, APP_NAME)
}

/// A text in the person's registry.
fn text(key: &str, name: &str) -> Option<String> {
    let (key, name) = (wide(key), wide(name));
    let mut buffer = vec![0u16; 1024];
    let mut size = (buffer.len() * 2) as u32;
    // SAFETY: the strings are NUL-terminated and outlive the call; the buffer's size in bytes is given.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buffer.as_mut_ptr().cast(),
            &mut size,
        )
    };
    if status != ERROR_SUCCESS {
        return None;
    }
    let length = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
    Some(String::from_utf16_lossy(&buffer[..length]))
}

/// Writes or removes the Run entry. Removing one that is not there is not an error.
fn set_run_entry(command: Option<&str>) -> Result<(), String> {
    let (key, name) = (wide(RUN), wide(APP_NAME));
    // SAFETY: the strings are NUL-terminated and outlive the calls; the data's size in bytes includes its NUL.
    let status = unsafe {
        match command {
            Some(command) => {
                let data = wide(command);
                RegSetKeyValueW(
                    HKEY_CURRENT_USER,
                    key.as_ptr(),
                    name.as_ptr(),
                    REG_SZ,
                    data.as_ptr().cast(),
                    (data.len() * 2) as u32,
                )
            }
            None => match RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr()) {
                ERROR_FILE_NOT_FOUND => ERROR_SUCCESS,
                other => other,
            },
        }
    };
    if status == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(format!("Windows refused to change the Run entry (error {status})"))
    }
}

#[cfg(test)]
mod tests {
    use windows_sys::Win32::System::Registry::{RegLoadAppKeyW, RegOverridePredefKey, KEY_ALL_ACCESS, REG_DWORD};

    use super::*;

    #[test]
    fn what_is_only_read_can_be_read() {
        let drivers = Windows.razer_drivers();
        assert!(drivers.iter().all(|name| name.to_ascii_lowercase().starts_with("rz")), "{drivers:?}");
        Windows.pointer_precision();
        Windows.high_contrast();
    }

    #[test]
    fn the_local_time_is_as_far_from_utc_as_windows_says() {
        let (key, name) = (wide(r"SYSTEM\CurrentControlSet\Control\TimeZoneInformation"), wide("ActiveTimeBias"));
        let (mut behind, mut size) = (0i32, 4);
        // SAFETY: the strings are NUL-terminated and outlive the call; the buffer is a DWORD and its size is given.
        let status = unsafe {
            let to = std::ptr::from_mut(&mut behind).cast();
            let none = std::ptr::null_mut();
            RegGetValueW(HKEY_LOCAL_MACHINE, key.as_ptr(), name.as_ptr(), RRF_RT_REG_DWORD, none, to, &mut size)
        };
        assert_eq!(status, ERROR_SUCCESS);
        let noon: u64 = 1_767_268_800_000; // 1 January 2026, 12:00 UTC
        for at in [noon, noon + 59_999, noon + 11 * 3_600_000, noon + 23 * 3_600_000] {
            let here = at.checked_add_signed(-i64::from(behind) * 60_000).expect("after 1970");
            assert_eq!(Windows.local_time(at), time_of_day(here));
        }
        Windows.local_time(u64::MAX);
    }

    #[test]
    fn keys_are_named_as_the_layouts_loaded_here_name_them() {
        use super::super::pretended::{TURKISH, US};
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetKeyboardLayoutList;
        let mut layouts: [HKL; 16] = [std::ptr::null_mut(); 16];
        // SAFETY: the list outlives the call and its length is given. No layout is loaded for this.
        let count = unsafe { GetKeyboardLayoutList(layouts.len() as i32, layouts.as_mut_ptr()) };
        let mut compared = 0;
        for &layout in &layouts[..count as usize] {
            // The upper half of the handle names the layout, the lower one the language it is used for.
            let rows = match layout as usize >> 16 & 0xFFFF {
                0x0409 => US,
                0x041F => TURKISH,
                _ => continue,
            };
            compared += 1;
            if rows == TURKISH {
                assert_eq!(typed(layout, 0x04, true), Some('^'), "a key that waits for a letter");
                assert_eq!(typed(layout, 0x1E, false), Some('a'), "which does not get its accent");
            }
            for (first, keys) in rows {
                for (scan, key) in (first..).zip(keys.chars()) {
                    assert_eq!(letter_in(layout, scan), Some(key), "{scan:#04X} of {layout:?}");
                }
            }
            for (scan, key) in
                [(0x39, "Space"), (0x1C, "Enter"), (0x01, "Esc"), (0x3B, "F1"), (0xE048, "Up"), (0x2A, "Shift")]
            {
                assert_eq!(letter_in(layout, scan), None, "{key}");
            }
            assert_eq!(
                (letter_in(layout, 0x37), letter_in(layout, 0xE035)),
                (Some('*'), Some('/')),
                "beside the numbers"
            );
        }
        // Not a failure on somebody else's computer, but it must not pass for a comparison either.
        #[allow(clippy::print_stderr)]
        if compared == 0 {
            eprintln!("nothing compared: neither a US nor a Turkish Q layout is loaded here");
        }
        Windows.letter_at(0x10);
    }

    #[test]
    fn pointer_precision_is_switched_with_the_values_of_windows_own_dialog() {
        assert_eq!((precision_values(true), precision_values(false)), ([6, 10, 1], [0, 0, 0]));
    }

    /// A registry of the test's own in a file, which this process takes for the person's until it is dropped.
    struct OwnRegistry {
        key: HKEY,
        folder: std::path::PathBuf,
    }

    impl OwnRegistry {
        fn new() -> Self {
            let folder = std::env::temp_dir().join(format!("myelin-registry-{}", std::process::id()));
            std::fs::create_dir(&folder).expect("a new folder");
            let file = wide(&folder.join("registry").to_string_lossy());
            let mut key: HKEY = std::ptr::null_mut();
            // SAFETY: the path is NUL-terminated and outlives the call; the key is closed when this is dropped.
            let loaded = unsafe { RegLoadAppKeyW(file.as_ptr(), &mut key, KEY_ALL_ACCESS, 0, 0) };
            assert_eq!(loaded, ERROR_SUCCESS, "a registry in a file");
            let own = Self { key, folder };
            let (sub, name) = (wide("Myelin test"), wide("own"));
            let one = 1u32;
            // SAFETY: the strings are NUL-terminated and outlive the calls; the data is a u32 and its size is given.
            unsafe {
                let mark = std::ptr::from_ref(&one).cast();
                assert_eq!(RegSetKeyValueW(key, sub.as_ptr(), name.as_ptr(), REG_DWORD, mark, 4), ERROR_SUCCESS);
                assert_eq!(RegOverridePredefKey(HKEY_CURRENT_USER, key), ERROR_SUCCESS);
            }
            // Nothing is written before it is certain where it goes.
            assert_eq!(number("Myelin test", "own"), Some(1), "this process sees the test's own registry");
            own
        }
    }

    impl Drop for OwnRegistry {
        fn drop(&mut self) {
            // SAFETY: gives the person's registry back to this process, and closes the key opened above.
            unsafe {
                RegOverridePredefKey(HKEY_CURRENT_USER, std::ptr::null_mut());
                RegCloseKey(self.key);
            }
            let removed = std::fs::remove_dir_all(&self.folder);
            if !std::thread::panicking() {
                removed.expect("the test's folder can be removed");
            }
        }
    }

    #[test]
    fn what_is_written_into_the_registry_is_read_back_and_taken_away() {
        let _own = OwnRegistry::new();
        assert_eq!(Windows.run_entry(), None);
        assert_eq!(Windows.set_run_entry(None), Ok(()), "removing one that is not there");
        let command = r#""C:\Çalışma\Myelin Mouse.exe" --tray"#;
        assert_eq!(Windows.set_run_entry(Some(command)), Ok(()));
        assert_eq!(Windows.run_entry().as_deref(), Some(command));
        assert_eq!(Windows.set_run_entry(None), Ok(()));
        assert_eq!(Windows.run_entry(), None);

        let notifier = String::from_utf16_lossy(&notifier_key());
        let named = || text(notifier.trim_end_matches('\0'), "DisplayName");
        name_notifier();
        assert_eq!(named().as_deref(), Some(APP_NAME));
        Windows.forget_notifier();
        assert_eq!(named(), None);

        assert!(Windows.apps_use_light_theme() && !Windows.taskbar_is_light(), "where Windows does not say");
    }
}
