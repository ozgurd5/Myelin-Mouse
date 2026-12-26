//! Drawing with GDI: fonts, words, areas, and the smooth shapes of `curves`. A window is drawn out of sight first and
//! shown in one piece, so nothing flickers.

use std::cell::Cell;
use std::ffi::c_void;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, RECT, SIZE};
use windows::Win32::Graphics::Gdi::{
    AddFontResourceExW, BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateDIBSection, CreateFontW,
    DeleteDC, DeleteObject, DrawTextW, EndPaint, EnumFontFamiliesExW, FillRect, GdiAlphaBlend, GdiFlush,
    GetStockObject, GetTextExtentPoint32W, SelectObject, SetBkMode, SetDCBrushColor, SetTextColor, SetWindowOrgEx,
    AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION, CLEARTYPE_QUALITY, DC_BRUSH,
    DEFAULT_CHARSET, DIB_RGB_COLORS, DRAW_TEXT_FORMAT, DT_CENTER, DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_RIGHT,
    DT_SINGLELINE, DT_VCENTER, FR_PRIVATE, FW_BOLD, FW_NORMAL, FW_SEMIBOLD, HBITMAP, HBRUSH, HDC, HFONT, HGDIOBJ,
    LOGFONTW, PAINTSTRUCT, SRCCOPY, TEXTMETRICW, TRANSPARENT,
};

use super::curves::{Picture, Shape};
use super::win;

const FAMILY: &str = "JetBrains Mono NL";

/// The two sizes of text, in units.
pub const TEXT: i32 = 13;
pub const HEADING: i32 = 15;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Face {
    /// Everything.
    Words,
    /// Bold, headings.
    Heading,
    /// 16, Windows' own signs.
    Signs,
    /// 32, above what stands instead of a screen.
    LargeSigns,
}

/// Whether Windows has both styles of the font. With one of them it would make the other up.
fn windows_has_it() -> bool {
    unsafe extern "system" fn each(font: *const LOGFONTW, _: *const TEXTMETRICW, _: u32, found: LPARAM) -> i32 {
        // SAFETY: Windows calls this inside the call below, with a font of its own and our number.
        unsafe {
            let bold = (*font).lfWeight >= FW_SEMIBOLD.0 as i32;
            if (*font).lfItalic == 0 {
                *(found.0 as *mut u32) |= if bold { 2 } else { 1 };
            }
        }
        1
    }
    let mut font = LOGFONTW { lfCharSet: DEFAULT_CHARSET, ..Default::default() };
    for (to, from) in font.lfFaceName.iter_mut().zip(FAMILY.encode_utf16()) {
        *to = from;
    }
    let mut found = 0u32;
    // SAFETY: the structure and the number live until the call returns.
    unsafe {
        let dc = CreateCompatibleDC(None);
        EnumFontFamiliesExW(dc, &font, Some(each), LPARAM(&raw mut found as isize), 0);
        let _ = DeleteDC(dc);
    }
    found == 3
}

/// The font's name: as Windows has it, or read from the folder `fonts` beside the program, or the one that is always
/// there.
pub fn family(installed: bool) -> &'static str {
    if installed && windows_has_it() {
        return FAMILY;
    }
    let beside = std::env::current_exe().ok().and_then(|exe| exe.parent().map(|folder| folder.join("fonts")));
    let read = |style: &str| {
        let Some(folder) = &beside else { return false };
        let file = win::wide(&folder.join(format!("JetBrainsMonoNL-{style}.ttf")).to_string_lossy());
        // SAFETY: the name has a zero at its end and lives until the call returns. The font is ours alone and goes with
        // us.
        unsafe { AddFontResourceExW(PCWSTR(file.as_ptr()), FR_PRIVATE, None) > 0 }
    };
    if read("Regular") && read("Bold") {
        FAMILY
    } else {
        "Consolas"
    }
}

/// What is made for one scale: fonts, and the way from units to pixels.
#[derive(Debug)]
pub struct Kit {
    pub dpi: u32,
    pub family: &'static str,
    fonts: [HFONT; 4],
    /// Only to measure with.
    dc: HDC,
    /// Of the letters: every one of them is as wide.
    letter: Cell<Option<i32>>,
}

impl Kit {
    pub fn new(dpi: u32, family: &'static str) -> Self {
        let make = |units: i32, weight: u32, name: &str| {
            let name = win::wide(name);
            let high = -scaled(units, dpi);
            // SAFETY: the name has a zero at its end and lives until the call returns.
            unsafe {
                CreateFontW(
                    high,
                    0,
                    0,
                    0,
                    weight as i32,
                    0,
                    0,
                    0,
                    DEFAULT_CHARSET,
                    Default::default(),
                    Default::default(),
                    CLEARTYPE_QUALITY,
                    0,
                    PCWSTR(name.as_ptr()),
                )
            }
        };
        let signs = |units| make(units, FW_NORMAL.0, "Segoe MDL2 Assets");
        let fonts = [make(TEXT, FW_NORMAL.0, family), make(HEADING, FW_BOLD.0, family), signs(16), signs(32)];
        // SAFETY: a memory DC of the screen's kind; deleted in `drop`.
        let dc = unsafe { CreateCompatibleDC(None) };
        Self { dpi, family, fonts, dc, letter: Cell::new(None) }
    }

    /// Units of 1/96 inch in pixels.
    pub fn px(&self, units: i32) -> i32 {
        scaled(units, self.dpi)
    }

    pub fn font(&self, face: Face) -> HFONT {
        self.fonts[face as usize]
    }

    pub fn wide(&self, text: &str, face: Face) -> i32 {
        let text: Vec<u16> = text.encode_utf16().collect();
        let mut size = SIZE::default();
        // SAFETY: the DC and the font are ours and alive; the text goes with its length.
        unsafe {
            SelectObject(self.dc, self.font(face).into());
            let _ = GetTextExtentPoint32W(self.dc, &text, &mut size);
        }
        size.cx
    }

    /// The width of so many letters: what is reserved for the longest text a value can have.
    pub fn letters(&self, count: i32) -> i32 {
        let one = self.letter.get().unwrap_or_else(|| self.wide("0", Face::Words));
        self.letter.set(Some(one));
        one * count
    }

    /// The same for what a button does: a shortcut is broken behind a "+", and the name of a key stays whole as long
    /// as a line has room for it.
    pub fn wrapped_keys(&self, text: &str, width: i32, face: Face) -> Vec<String> {
        let mut lines = vec![String::new()];
        for key in text.split_inclusive('+') {
            match lines.last_mut() {
                Some(line) if line.is_empty() || self.wide(&format!("{line}{key}"), face) <= width => {
                    line.push_str(key);
                }
                _ => lines.push(key.into()),
            }
        }
        let words = lines.iter().flat_map(|line| self.wrapped(line, width, face));
        words.flat_map(|line| self.broken(line, width, face)).collect()
    }

    /// A line that is too wide, broken wherever it has to be.
    fn broken(&self, mut line: String, width: i32, face: Face) -> Vec<String> {
        let mut lines = Vec::new();
        while self.wide(&line, face) > width {
            let ends = line.char_indices().map(|(at, _)| at).skip(1);
            // At least one letter, however little room there is.
            let Some(first) = ends.clone().next() else { break };
            let end = ends.take_while(|end| self.wide(&line[..*end], face) <= width).last().unwrap_or(first);
            let rest = line.split_off(end);
            lines.push(std::mem::replace(&mut line, rest));
        }
        lines.push(line);
        lines
    }

    /// The text in lines that are not wider than `width`, broken between words.
    pub fn wrapped(&self, text: &str, width: i32, face: Face) -> Vec<String> {
        let mut lines = Vec::new();
        for part in text.split('\n') {
            let mut line = String::new();
            for word in part.split(' ') {
                let longer = if line.is_empty() { word.to_owned() } else { format!("{line} {word}") };
                if line.is_empty() || self.wide(&longer, face) <= width {
                    line = longer;
                } else {
                    lines.push(std::mem::replace(&mut line, word.to_owned()));
                }
            }
            lines.push(line);
        }
        lines
    }
}

impl Drop for Kit {
    fn drop(&mut self) {
        // SAFETY: made in `new` and used by nobody else; the DC goes first, so none of the fonts is selected any more.
        unsafe {
            let _ = DeleteDC(self.dc);
            for font in self.fonts {
                let _ = DeleteObject(font.into());
            }
        }
    }
}

pub fn scaled(units: i32, dpi: u32) -> i32 {
    (units as f32 * dpi as f32 / 96.0).round() as i32
}

fn color(rgb: u32) -> COLORREF {
    COLORREF((rgb & 255) << 16 | rgb & 0xFF00 | (rgb >> 16) & 255)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Left,
    Middle,
    Right,
}

/// Where a window is being drawn.
pub struct Canvas<'a> {
    dc: HDC,
    pub kit: &'a Kit,
    /// Only what lies in here is asked for.
    pub part: RECT,
}

impl Canvas<'_> {
    pub fn fill(&self, r: RECT, rgb: u32) {
        // SAFETY: the DC is alive as long as the canvas; the brush is Windows' own.
        unsafe {
            SetDCBrushColor(self.dc, color(rgb));
            FillRect(self.dc, &r, HBRUSH(GetStockObject(DC_BRUSH).0));
        }
    }

    /// An edge that lies inside `r`.
    pub fn edge(&self, r: RECT, wide: i32, rgb: u32) {
        let RECT { left, top, right, bottom } = r;
        self.fill(RECT { left, top, right, bottom: top + wide }, rgb);
        self.fill(RECT { left, top: bottom - wide, right, bottom }, rgb);
        self.fill(RECT { left, top, right: left + wide, bottom }, rgb);
        self.fill(RECT { left: right - wide, top, right, bottom }, rgb);
    }

    /// One line of text, in the middle of the height. What does not fit ends in three dots.
    pub fn words(&self, text: &str, r: RECT, side: Side, face: Face, rgb: u32) {
        let how = match side {
            Side::Left => DT_LEFT,
            Side::Middle => DT_CENTER,
            Side::Right => DT_RIGHT,
        };
        self.text(text, r, how | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS, face, rgb);
    }

    pub fn sign(&self, sign: char, r: RECT, rgb: u32) {
        self.sign_of(sign, r, Face::Signs, rgb);
    }

    pub fn sign_of(&self, sign: char, r: RECT, face: Face, rgb: u32) {
        let how = DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX;
        self.text(sign.encode_utf8(&mut [0; 4]), r, how, face, rgb);
    }

    fn text(&self, text: &str, mut r: RECT, how: DRAW_TEXT_FORMAT, face: Face, rgb: u32) {
        let mut text: Vec<u16> = text.encode_utf16().collect();
        if text.is_empty() {
            return;
        }
        // SAFETY: DC and font are alive; the text goes with its length, and nothing here lets Windows write into it.
        unsafe {
            SelectObject(self.dc, self.kit.font(face).into());
            SetTextColor(self.dc, color(rgb));
            DrawTextW(self.dc, &mut text, &mut r, how);
        }
    }

    /// Smooth shapes, one over the other.
    pub fn shapes(&self, shapes: &[(Shape, u32)]) {
        let Some(area) = shapes
            .iter()
            .map(|(shape, _)| shape.bounds())
            .reduce(|a, b| (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3)))
        else {
            return;
        };
        self.smooth(area, |picture| {
            for (shape, rgb) in shapes {
                picture.lay(shape, *rgb);
            }
        });
    }

    /// One shape in several colors that go over into each other, from the top or from the left.
    pub fn blend(&self, shape: &Shape, colors: &[u32], from_top: bool) {
        let area = shape.bounds();
        let (from, long) = if from_top { (area.1, area.3 - area.1) } else { (area.0, area.2 - area.0) };
        self.smooth(area, |picture| {
            picture.lay_in(shape, |x, y| {
                between(colors, (if from_top { y } else { x } - from) as f32 / (long - 1).max(1) as f32)
            });
        });
    }

    fn smooth(&self, area: (i32, i32, i32, i32), lay: impl FnOnce(&mut Picture)) {
        let (left, top) = (area.0.max(self.part.left), area.1.max(self.part.top));
        let (wide, high) = (area.2.min(self.part.right) - left, area.3.min(self.part.bottom) - top);
        if wide <= 0 || high <= 0 {
            return;
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: wide,
                biHeight: -high,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        // SAFETY: Windows gives `wide * high` pixels of four bytes, all zero, that live until the bitmap is deleted;
        // the slice is gone by then.
        unsafe {
            let Ok(bitmap) = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0) else { return };
            let pixels = std::slice::from_raw_parts_mut(bits.cast::<u32>(), (wide * high) as usize);
            let mut picture = Picture { left, top, width: wide, pixels };
            lay(&mut picture);
            let dc = CreateCompatibleDC(Some(self.dc));
            let before = SelectObject(dc, bitmap.into());
            let how = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            let _ = GdiAlphaBlend(self.dc, left, top, wide, high, dc, 0, 0, wide, high, how);
            SelectObject(dc, before);
            let _ = DeleteDC(dc);
            let _ = DeleteObject(bitmap.into());
        }
    }
}

/// The color at `part`, from 0 to 1, of a row of colors.
fn between(colors: &[u32], part: f32) -> u32 {
    let Some(last) = colors.len().checked_sub(1) else { return 0 };
    let at = part.clamp(0.0, 1.0) * last as f32;
    let (a, b) = (colors[at as usize], colors[(at as usize + 1).min(last)]);
    let one = |shift: u32| {
        let (a, b) = (((a >> shift) & 255) as f32, ((b >> shift) & 255) as f32);
        ((a + (b - a) * at.fract()).round() as u32) << shift
    };
    one(16) | one(8) | one(0)
}

/// Draws what a window asks to have drawn. `down` is how far its content is scrolled: `draw` counts from the top of it.
pub fn paint(window: HWND, kit: &Kit, down: i32, draw: impl FnOnce(&Canvas)) {
    // SAFETY: everything that is made here is deleted here, after what was selected before is selected again.
    unsafe {
        let mut ps = PAINTSTRUCT::default();
        let screen = BeginPaint(window, &mut ps);
        let r = ps.rcPaint;
        let (wide, high) = (r.right - r.left, r.bottom - r.top);
        if wide > 0 && high > 0 {
            let dc = CreateCompatibleDC(Some(screen));
            let bitmap: HBITMAP = CreateCompatibleBitmap(screen, wide, high);
            let before = SelectObject(dc, bitmap.into());
            let font: HGDIOBJ = SelectObject(dc, kit.font(Face::Words).into());
            SetBkMode(dc, TRANSPARENT);
            let _ = SetWindowOrgEx(dc, r.left, r.top + down, None);
            draw(&Canvas { dc, kit, part: RECT { top: r.top + down, bottom: r.bottom + down, ..r } });
            let _ = SetWindowOrgEx(dc, 0, 0, None);
            let _ = BitBlt(screen, r.left, r.top, wide, high, Some(dc), 0, 0, SRCCOPY);
            SelectObject(dc, font);
            SelectObject(dc, before);
            let _ = DeleteDC(dc);
            let _ = DeleteObject(bitmap.into());
        }
        let _ = EndPaint(window, &ps);
        let _ = GdiFlush();
    }
}

/// The ground and the letters of one of Windows' own fields; the answer to `WM_CTLCOLOREDIT`.
pub fn field_colors(dc: HDC, ground: u32, words: u32) -> isize {
    // SAFETY: the DC is the one of the message; the brush is Windows' own and stays.
    unsafe {
        SetTextColor(dc, color(words));
        windows::Win32::Graphics::Gdi::SetBkColor(dc, color(ground));
        SetDCBrushColor(dc, color(ground));
        GetStockObject(DC_BRUSH).0 as isize
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shortcut_is_broken_between_its_keys_and_in_a_name_only_without_room() {
        let kit = Kit::new(96, "Consolas");
        let lines = |text: &str, letters: i32| kit.wrapped_keys(text, kit.letters(letters), Face::Words);
        let long = "Ctrl+Shift+Alt+Win+Print Screen";
        assert_eq!(lines(long, 20), ["Ctrl+Shift+Alt+Win+", "Print Screen"]);
        assert_eq!(lines(long, 9), ["Ctrl+", "Shift+", "Alt+Win+", "Print", "Screen"]);
        assert_eq!(lines(long, 4), ["Ctrl", "+", "Shif", "t+", "Alt+", "Win+", "Prin", "t", "Scre", "en"]);
        assert_eq!(lines("Größe", 0), ["G", "r", "ö", "ß", "e"], "it always goes on");
        assert_eq!(lines("Mute", 4), ["Mute"]);
        assert_eq!(lines("", 4), [""]);
    }

    #[test]
    fn colors_go_over_into_each_other() {
        let colors = [0xFF0000, 0x00FF00, 0x0000FF];
        assert_eq!(
            (between(&colors, 0.0), between(&colors, 0.5), between(&colors, 1.0)),
            (0xFF0000, 0x00FF00, 0x0000FF)
        );
        assert_eq!(between(&colors, 0.25), 0x808000);
        assert_eq!((between(&[0x123456], 0.7), between(&[], 0.7)), (0x123456, 0));
    }
}
