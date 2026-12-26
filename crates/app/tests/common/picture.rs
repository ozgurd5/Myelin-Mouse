//! Pictures of a window on the desktop that nobody sees.

use std::path::Path;
use std::time::{Duration, Instant};
use std::{env, fs, thread};

use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GdiFlush, GetDC, ReleaseDC, SelectObject,
    BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, HDC, SRCCOPY,
};
use windows::Win32::Storage::Xps::{PrintWindow, PRINT_WINDOW_FLAGS};
use windows::Win32::UI::WindowsAndMessaging::GetClassNameW;

use super::{inside, patience, place};

/// Windows draws no menu on the desktop of the tests: its picture would show what stands on the visible screen there,
/// and that is somebody's own.
#[track_caller]
fn is_no_menu(window: HWND) {
    let mut class = [0u16; 16];
    // SAFETY: the buffer lives here.
    let long = unsafe { GetClassNameW(window, &mut class) };
    assert_ne!(String::from_utf16_lossy(&class[..long as usize]), "#32768", "no picture of a menu");
}

pub struct Picture {
    pub width: i32,
    pub height: i32,
    /// `0xRRGGBB`, from the top.
    pixels: Vec<u32>,
}

impl Picture {
    /// Of the whole window with its title, or only of its inside.
    #[track_caller]
    pub fn of(window: HWND, whole: bool) -> Self {
        // What a window has drawn stands in its picture with Windows' next frame, not before.
        // SAFETY: no parameters.
        let _ = unsafe { DwmFlush() };
        Self::once_there(window, whole)
    }

    /// The same as soon as Windows has a picture of the window. It has none of a new one until its window manager has
    /// taken it over, which a busy computer puts off for half a second and more. Until then it says that all went well,
    /// and gives nothing but black.
    #[track_caller]
    pub fn once_there(window: HWND, whole: bool) -> Self {
        let end = Instant::now() + patience();
        loop {
            let picture = Self::at_once(window, whole);
            if picture.pixels.iter().any(|p| *p != 0) {
                return picture;
            }
            assert!(Instant::now() < end, "Windows has no picture of the window");
            // SAFETY: no parameters.
            if unsafe { DwmFlush() }.is_err() {
                thread::sleep(Duration::from_millis(10));
            }
        }
    }

    #[track_caller]
    fn at_once(window: HWND, whole: bool) -> Self {
        is_no_menu(window);
        let r = if whole { place(window) } else { inside(window) };
        const ONLY_INSIDE: u32 = 1;
        const EVERYTHING: u32 = 2;
        let how = if whole { EVERYTHING } else { EVERYTHING | ONLY_INSIDE };
        Self::take(r.right - r.left, r.bottom - r.top, |dc| {
            // SAFETY: the bitmap in the context is as large as what is drawn.
            let done = unsafe { PrintWindow(window, dc, PRINT_WINDOW_FLAGS(how)) };
            assert!(done.as_bool(), "a picture of the window");
        })
    }

    /// Of the inside as it stands there now; the window is not asked to draw. Looking this way between the return of a
    /// minimized window and its next picture spoils that picture, in any program.
    #[track_caller]
    pub fn seen(window: HWND) -> Self {
        is_no_menu(window);
        let r = inside(window);
        let (width, height) = (r.right - r.left, r.bottom - r.top);
        Self::take(width, height, |dc| {
            // SAFETY: the context of the window is given back.
            unsafe {
                let from = GetDC(Some(window));
                BitBlt(dc, 0, 0, width, height, Some(from), 0, 0, SRCCOPY).expect("what stands there");
                ReleaseDC(Some(window), from);
            }
        })
    }

    /// What a person sees there on the visible screen. Only `seen.rs` calls this, for places where the program is.
    pub fn of_the_screen(r: RECT) -> Self {
        let (width, height) = (r.right - r.left, r.bottom - r.top);
        Self::take(width, height, |dc| {
            // SAFETY: the context of the screen is given back.
            unsafe {
                let from = GetDC(None);
                BitBlt(dc, 0, 0, width, height, Some(from), r.left, r.top, SRCCOPY).expect("what stands there");
                ReleaseDC(None, from);
            }
        })
    }

    /// How much of it is bright, in percent.
    pub fn bright(&self) -> usize {
        let is_bright = |p: &&u32| [*p >> 16 & 255, *p >> 8 & 255, *p & 255].iter().all(|part| *part > 0xB0);
        self.pixels.iter().filter(is_bright).count() * 100 / self.pixels.len().max(1)
    }

    fn take(width: i32, height: i32, draw: impl FnOnce(HDC)) -> Self {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        // SAFETY: Windows gives `width * height` pixels, which are copied before the bitmap goes.
        unsafe {
            let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0).expect("a bitmap");
            let dc = CreateCompatibleDC(None);
            let before = SelectObject(dc, bitmap.into());
            draw(dc);
            let _ = GdiFlush();
            let pixels = std::slice::from_raw_parts(bits.cast::<u32>(), (width * height) as usize);
            let pixels = pixels.iter().map(|p| p & 0xFF_FFFF).collect();
            SelectObject(dc, before);
            let _ = DeleteDC(dc);
            let _ = DeleteObject(bitmap.into());
            Self { width, height, pixels }
        }
    }

    pub fn at(&self, x: i32, y: i32) -> u32 {
        self.pixels[(y * self.width + x) as usize]
    }

    /// How many different colors stand in it.
    pub fn colors(&self) -> usize {
        self.pixels.iter().collect::<std::collections::HashSet<_>>().len()
    }

    pub fn is_like(&self, other: &Self) -> bool {
        self.width == other.width && self.pixels == other.pixels
    }

    /// How many points are not the same in another picture; all of them where the size is another one.
    pub fn others(&self, other: &Self) -> usize {
        if (self.width, self.height) != (other.width, other.height) {
            return self.pixels.len();
        }
        self.pixels.iter().zip(&other.pixels).filter(|(one, other)| one != other).count()
    }

    /// Whether a part of two pictures of the same size is the same.
    pub fn same_in(&self, other: &Self, part: RECT) -> bool {
        (part.top.max(0)..part.bottom.min(self.height))
            .all(|y| (part.left.max(0)..part.right.min(self.width)).all(|x| self.at(x, y) == other.at(x, y)))
    }

    /// How often a color stands in it.
    pub fn count(&self, color: u32) -> usize {
        self.pixels.iter().filter(|p| **p == color).count()
    }

    /// Kept to be looked at, where `MYELIN_PICTURES` names a folder; otherwise nowhere.
    pub fn keep(&self, name: &str) {
        let Some(folder) = env::var_os("MYELIN_PICTURES") else { return };
        let size = 54 + 4 * self.pixels.len() as u32;
        let mut file = Vec::with_capacity(size as usize);
        file.extend(b"BM");
        file.extend(size.to_le_bytes());
        file.extend([0; 4]);
        file.extend(54u32.to_le_bytes());
        file.extend(40u32.to_le_bytes());
        file.extend(self.width.to_le_bytes());
        file.extend((-self.height).to_le_bytes());
        file.extend(1u16.to_le_bytes());
        file.extend(32u16.to_le_bytes());
        file.extend([0; 24]);
        file.extend(self.pixels.iter().flat_map(|p| p.to_le_bytes()));
        fs::write(Path::new(&folder).join(format!("{name}.bmp")), file).expect("the folder for pictures");
    }
}
