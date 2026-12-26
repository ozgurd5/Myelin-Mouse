// Counts raw mouse reports per second, per device, for N seconds (argument, default 20): how often each mouse
// actually reports while it moves. Prints each second's busiest count and, at the end, the highest per device.
use std::collections::HashMap;
use std::time::{Duration, Instant};
use windows::core::w;
use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::*;
use windows::Win32::UI::WindowsAndMessaging::*;

static mut COUNTS: Option<HashMap<isize, u32>> = None;
/// Per device: the sum of |dx| + |dy|, and the net dx, in counts.
static mut MOVED: Option<HashMap<isize, (i64, i64)>> = None;

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == WM_INPUT {
        let mut raw = RAWINPUT::default();
        let mut size = std::mem::size_of::<RAWINPUT>() as u32;
        GetRawInputData(HRAWINPUT(lp.0 as _), RID_INPUT, Some(&mut raw as *mut _ as _), &mut size, std::mem::size_of::<RAWINPUTHEADER>() as u32);
        let device = raw.header.hDevice.0 as isize;
        let (dx, dy) = (raw.data.mouse.lLastX as i64, raw.data.mouse.lLastY as i64);
        #[allow(static_mut_refs)]
        if let Some(c) = COUNTS.as_mut() { *c.entry(device).or_default() += 1; }
        #[allow(static_mut_refs)]
        if let Some(m) = MOVED.as_mut() { let e = m.entry(device).or_default(); e.0 += dx.abs() + dy.abs(); e.1 += dx; }
    }
    DefWindowProcW(hwnd, msg, wp, lp)
}

fn name(device: isize) -> String {
    unsafe {
        let mut len = 0u32;
        GetRawInputDeviceInfoW(Some(HANDLE(device as _)), RIDI_DEVICENAME, None, &mut len);
        let mut buf = vec![0u16; len as usize];
        GetRawInputDeviceInfoW(Some(HANDLE(device as _)), RIDI_DEVICENAME, Some(buf.as_mut_ptr() as _), &mut len);
        String::from_utf16_lossy(&buf).trim_end_matches('\0').to_string()
    }
}

fn main() {
    let secs: u64 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(20);
    unsafe {
        COUNTS = Some(HashMap::new());
        MOVED = Some(HashMap::new());
        let instance = GetModuleHandleW(None).unwrap();
        let class = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: instance.into(), lpszClassName: w!("ratecount"), ..Default::default() };
        RegisterClassW(&class);
        let hwnd = CreateWindowExW(Default::default(), w!("ratecount"), w!("ratecount"), Default::default(), 0, 0, 0, 0, Some(HWND_MESSAGE), None, Some(instance.into()), None).unwrap();
        let rid = RAWINPUTDEVICE { usUsagePage: 0x01, usUsage: 0x02, dwFlags: RIDEV_INPUTSINK, hwndTarget: hwnd };
        RegisterRawInputDevices(&[rid], std::mem::size_of::<RAWINPUTDEVICE>() as u32).unwrap();
        // "watch": for <secs> seconds, a line "moved <epoch ms>" at most twice a second while the device named by the
        // third argument reports (it moves or a button is pressed).
        if std::env::args().nth(2).as_deref() == Some("watch") {
            let only = std::env::args().nth(3).map(|f| f.to_lowercase()).unwrap_or_default();
            let start = Instant::now();
            let mut tick = Instant::now();
            println!("watching");
            while start.elapsed() < Duration::from_secs(secs) {
                let mut msg = MSG::default();
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() { DispatchMessageW(&msg); }
                std::thread::sleep(Duration::from_millis(5));
                if tick.elapsed() >= Duration::from_millis(500) {
                    tick = Instant::now();
                    #[allow(static_mut_refs)]
                    let counts = COUNTS.replace(HashMap::new()).unwrap();
                    if counts.keys().any(|d| name(*d).to_lowercase().contains(only.as_str())) {
                        let epoch = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis();
                        println!("moved {epoch}");
                        use std::io::Write;
                        let _ = std::io::stdout().flush();
                    }
                }
            }
            return;
        }
        // Wait (up to 10 minutes) until the mouse moves steadily: 3 seconds in a row with 20 reports or more.
        println!("waiting for the mouse to move");
        let waited = Instant::now();
        let mut steady = 0;
        let mut tick = Instant::now();
        while steady < 3 && waited.elapsed() < Duration::from_secs(600) {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() { DispatchMessageW(&msg); }
            std::thread::sleep(Duration::from_millis(1));
            #[allow(static_mut_refs)]
            if std::env::args().nth(2).as_deref() == Some("first") && COUNTS.as_ref().is_some_and(|c| !c.is_empty()) {
                let epoch = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis();
                println!("first report at {epoch}");
                return;
            }
            if tick.elapsed() >= Duration::from_secs(1) {
                tick = Instant::now();
                #[allow(static_mut_refs)]
                let counts = COUNTS.replace(HashMap::new()).unwrap();
                // An optional third argument: only a device whose name holds it counts (e.g. 068e, the mouse on Bluetooth).
                let only = std::env::args().nth(3).map(|f| f.to_lowercase());
                let wanted = |d: &isize| only.as_ref().is_none_or(|f| name(*d).to_lowercase().contains(f.as_str()));
                steady = if counts.iter().any(|(d, n)| *n >= 20 && wanted(d)) { steady + 1 } else { 0 };
            }
        }
        #[allow(static_mut_refs)]
        { MOVED.replace(HashMap::new()); }
        let start = Instant::now();
        let mut tick = Instant::now();
        let mut last = windows::Win32::Foundation::POINT::default();
        let _ = GetCursorPos(&mut last);
        let mut pixels: i64 = 0;
        let mut best: HashMap<isize, u32> = HashMap::new();
        println!("counting for {secs} s: move the mouse in circles, steadily and fast");
        while start.elapsed() < Duration::from_secs(secs) {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() { DispatchMessageW(&msg); }
            let mut now = windows::Win32::Foundation::POINT::default();
            let _ = GetCursorPos(&mut now);
            pixels += ((now.x - last.x).abs() + (now.y - last.y).abs()) as i64;
            last = now;
            std::thread::sleep(Duration::from_millis(1));
            if tick.elapsed() >= Duration::from_secs(1) {
                tick = Instant::now();
                #[allow(static_mut_refs)]
                let counts = COUNTS.replace(HashMap::new()).unwrap();
                let line: Vec<String> = counts.iter().map(|(d, n)| { let b = best.entry(*d).or_default(); *b = (*b).max(*n); format!("{n}") }).collect();
                println!("{:>3}s: {}", start.elapsed().as_secs(), line.join(" "));
            }
        }
        #[allow(static_mut_refs)]
        let moved = MOVED.take().unwrap();
        for (d, n) in &best {
            let (total, net) = moved.get(d).copied().unwrap_or_default();
            println!("highest {n}/s  moved {total} counts, net x {net}; the pointer moved {pixels} pixels, {:.2} per count  {}", pixels as f64 / total.max(1) as f64, name(*d));
        }
    }
}
