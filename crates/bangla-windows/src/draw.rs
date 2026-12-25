//! Measuring and painting the popup and the tray icon. Text goes through GDI,
//! which shapes Bangla conjuncts; shapes are drawn here, with smooth edges.

use crate::composer::View;
use std::ptr::{null, null_mut};
use windows_sys::core::w;
use windows_sys::Win32::Foundation::{RECT, SIZE};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::WindowsAndMessaging::{CreateIconIndirect, HICON, ICONINFO};

/// 0xRRGGBB, as it is in a bitmap.
type Rgb = u32;

const GREEN: Rgb = 0x0B6B52;
const GREY: Rgb = 0x6B7280;
const WHITE: Rgb = 0xFFFFFF;

pub struct Theme {
    background: Rgb,
    pub border: Rgb,
    text: Rgb,
    /// Completions: longer than what was typed.
    soft: Rgb,
    muted: Rgb,
    accent: Rgb,
    on_accent: Rgb,
    hover: Rgb,
}

pub const LIGHT: Theme = Theme {
    background: 0xFFFFFF,
    border: 0xD3DBD7,
    text: 0x16211C,
    soft: 0x5F6F68,
    muted: 0x6F7D77,
    accent: GREEN,
    on_accent: WHITE,
    hover: 0xE9F2EE,
};

pub const DARK: Theme = Theme {
    background: 0x1F2523,
    border: 0x3B4541,
    text: 0xEDF3F0,
    soft: 0xA3B2AB,
    muted: 0x8C9A94,
    accent: 0x5CC9A7,
    on_accent: 0x07261D,
    hover: 0x2C3531,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Panel {
    View(View),
    /// Shown briefly after switching between Bangla and English.
    Mode {
        bangla: bool,
    },
}

/// Fonts and distances for one display scale.
pub struct Style {
    pub dpi: i32,
    dc: HDC,
    word: HFONT,
    hint: HFONT,
    roman: HFONT,
    number: HFONT,
}

/// Where things are inside the popup.
#[derive(Default)]
pub struct Layout {
    pub size: SIZE,
    header: RECT,
    pub cells: Vec<RECT>,
}

const PADDING: i32 = 5;
const HEADER: i32 = 27;
const ROW: i32 = 33;
const HINT_ROW: i32 = 30;
const NUMBER: i32 = 26;
const MARGIN: i32 = 11;
const MIN_WIDTH: i32 = 168;
const MAX_WIDTH: i32 = 420;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

fn font(face: *const u16, height: i32, weight: u32, quality: FONT_QUALITY) -> HFONT {
    unsafe {
        CreateFontW(
            -height,
            0,
            0,
            0,
            weight as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET as u32,
            OUT_DEFAULT_PRECIS as u32,
            CLIP_DEFAULT_PRECIS as u32,
            quality as u32,
            (DEFAULT_PITCH | FF_DONTCARE) as u32,
            face,
        )
    }
}

impl Style {
    pub fn new(dpi: i32) -> Style {
        let px = |n: i32| (n * dpi + 48) / 96;
        let make = |face, height, weight| font(face, px(height), weight, CLEARTYPE_QUALITY);
        Style {
            dpi,
            dc: unsafe { CreateCompatibleDC(null_mut()) },
            word: make(w!("Nirmala UI"), 20, FW_NORMAL),
            hint: make(w!("Nirmala UI"), 17, FW_NORMAL),
            roman: make(w!("Segoe UI"), 14, FW_SEMIBOLD),
            number: make(w!("Segoe UI"), 12, FW_NORMAL),
        }
    }

    pub fn px(&self, n: i32) -> i32 {
        (n * self.dpi + 48) / 96
    }

    /// The tallest a list of candidates gets.
    pub fn full_height(&self) -> i32 {
        self.px(2 * PADDING + HEADER + 7 * ROW)
    }

    fn width(&self, font: HFONT, text: &str) -> i32 {
        let text = wide(text);
        let mut size = SIZE::default();
        unsafe {
            SelectObject(self.dc, font);
            GetTextExtentPoint32W(self.dc, text.as_ptr(), text.len() as i32, &mut size);
        }
        size.cx
    }

    /// `at_least` keeps the popup from shrinking while a word is typed.
    pub fn layout(&self, panel: &Panel, at_least: SIZE) -> Layout {
        let (pad, margin) = (self.px(PADDING), self.px(MARGIN));
        let limit = |w: i32| w.min(self.px(MAX_WIDTH));
        let mut layout = Layout::default();
        match panel {
            Panel::View(View::Word { roman, items, .. }) => {
                let widest = items.iter().map(|i| self.width(self.word, &i.text)).max().unwrap_or(0);
                let words = self.px(NUMBER) + widest + margin;
                let header = 2 * margin + self.width(self.roman, roman);
                let width = limit(words.max(header) + 2 * pad).max(self.px(MIN_WIDTH)).max(at_least.cx);
                let row = |top: i32, height: i32| RECT { left: pad, top, right: width - pad, bottom: top + height };
                layout.header = row(pad, self.px(HEADER));
                let top = |i: usize| layout.header.bottom + i as i32 * self.px(ROW);
                layout.cells = (0..items.len()).map(|i| row(top(i), self.px(ROW))).collect();
                let height = top(items.len()) + pad;
                layout.size = SIZE { cx: width, cy: height.max(at_least.cy) };
            }
            Panel::View(View::Next(words)) => {
                let mut x = pad;
                let height = self.px(HINT_ROW);
                for word in words {
                    let w = self.width(self.hint, word) + 2 * margin;
                    layout.cells.push(RECT { left: x, top: pad, right: x + w, bottom: pad + height });
                    x += w;
                }
                layout.size = SIZE { cx: x + pad, cy: height + 2 * pad };
            }
            Panel::Mode { bangla } => {
                let height = self.px(HINT_ROW);
                let right = pad + 2 * margin + self.width(self.hint, mode_name(*bangla));
                layout.header = RECT { left: pad, top: pad, right, bottom: pad + height };
                layout.size = SIZE { cx: right + pad, cy: height + 2 * pad };
            }
            Panel::View(View::Hidden) => {}
        }
        layout
    }

    pub fn paint(&self, panel: &Panel, layout: &Layout, theme: &Theme, border: bool, hover: Option<usize>) -> Canvas {
        let mut canvas = Canvas::new(layout.size.cx, layout.size.cy);
        let all = RECT { left: 0, top: 0, right: layout.size.cx, bottom: layout.size.cy };
        if border {
            canvas.fill(all, 0, theme.border);
        }
        let edge = border as i32;
        canvas.fill(inset(all, edge, edge), 0, theme.background);
        let radius = self.px(5);
        let margin = self.px(MARGIN);
        match panel {
            Panel::View(View::Word { roman, items, selected }) => {
                canvas.text(self.roman, roman, inset(layout.header, margin, 0), theme.accent, DT_LEFT);
                for (i, (item, cell)) in items.iter().zip(&layout.cells).enumerate() {
                    let (text, number) = if i == *selected {
                        canvas.fill(*cell, radius, theme.accent);
                        (theme.on_accent, theme.on_accent)
                    } else {
                        if hover == Some(i) {
                            canvas.fill(*cell, radius, theme.hover);
                        }
                        (if item.completion { theme.soft } else { theme.text }, theme.muted)
                    };
                    let split = cell.left + self.px(NUMBER);
                    canvas.text(self.number, &(i + 1).to_string(), RECT { right: split, ..*cell }, number, DT_CENTER);
                    let word = RECT { left: split, right: cell.right - self.px(4), ..*cell };
                    canvas.text(self.word, &item.text, word, text, DT_LEFT);
                }
            }
            Panel::View(View::Next(words)) => {
                for (i, (word, cell)) in words.iter().zip(&layout.cells).enumerate() {
                    if hover == Some(i) {
                        canvas.fill(*cell, radius, theme.hover);
                    }
                    let color = if hover == Some(i) { theme.text } else { theme.soft };
                    canvas.text(self.hint, word, *cell, color, DT_CENTER);
                }
            }
            Panel::Mode { bangla } => {
                let color = if *bangla { theme.accent } else { theme.soft };
                canvas.text(self.hint, mode_name(*bangla), layout.header, color, DT_CENTER);
            }
            Panel::View(View::Hidden) => {}
        }
        canvas
    }
}

impl Drop for Style {
    fn drop(&mut self) {
        unsafe {
            DeleteDC(self.dc);
            for font in [self.word, self.hint, self.roman, self.number] {
                DeleteObject(font);
            }
        }
    }
}

fn mode_name(bangla: bool) -> &'static str {
    if bangla {
        "বাংলা"
    } else {
        "English"
    }
}

fn inset(r: RECT, x: i32, y: i32) -> RECT {
    RECT { left: r.left + x, top: r.top + y, right: r.right - x, bottom: r.bottom - y }
}

/// An off-screen bitmap whose pixels can be reached directly.
pub struct Canvas {
    pub dc: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    pixels: *mut Rgb,
    width: i32,
    height: i32,
}

impl Canvas {
    fn new(width: i32, height: i32) -> Canvas {
        let (width, height) = (width.max(1), height.max(1));
        let header = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            // Negative: the first row is the top one.
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        };
        let info = BITMAPINFO { bmiHeader: header, ..Default::default() };
        let mut pixels = null_mut();
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut pixels, null_mut(), 0);
            let previous = SelectObject(dc, bitmap);
            Canvas { dc, bitmap, previous, pixels: pixels.cast(), width, height }
        }
    }

    pub fn pixels(&mut self) -> &mut [Rgb] {
        if self.pixels.is_null() {
            return &mut [];
        }
        unsafe {
            // Text drawn so far may still be on its way.
            GdiFlush();
            std::slice::from_raw_parts_mut(self.pixels, (self.width * self.height) as usize)
        }
    }

    fn fill(&mut self, r: RECT, radius: i32, color: Rgb) {
        let width = self.width;
        for (i, pixel) in self.pixels().iter_mut().enumerate() {
            let (x, y) = (i as i32 % width, i as i32 / width);
            *pixel = mix(*pixel, color, coverage(&r, radius, x, y));
        }
    }

    fn text(&mut self, font: HFONT, text: &str, mut r: RECT, color: Rgb, align: DRAW_TEXT_FORMAT) {
        let text = wide(text);
        let [_, red, green, blue] = color.to_be_bytes();
        unsafe {
            SelectObject(self.dc, font);
            SetBkMode(self.dc, TRANSPARENT as i32);
            SetTextColor(self.dc, u32::from_be_bytes([0, blue, green, red]));
            let format = align | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS;
            DrawTextW(self.dc, text.as_ptr(), text.len() as i32, &mut r, format);
        }
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.previous);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}

/// How much of the pixel lies inside the rounded rectangle, 0 to 255.
fn coverage(r: &RECT, radius: i32, x: i32, y: i32) -> u32 {
    if x < r.left || x >= r.right || y < r.top || y >= r.bottom {
        return 0;
    }
    if radius == 0 {
        return 255;
    }
    // Distance into the corner square, measured from the arc's centre.
    let into = |p: i32, from: i32, to: i32| {
        let p = p as f32 + 0.5;
        (from as f32 + radius as f32 - p).max(p - (to - radius) as f32).max(0.0)
    };
    let distance = into(x, r.left, r.right).hypot(into(y, r.top, r.bottom));
    ((radius as f32 + 0.5 - distance).clamp(0.0, 1.0) * 255.0) as u32
}

fn mix(from: Rgb, to: Rgb, amount: u32) -> Rgb {
    let channel = |shift: u32| {
        let (a, b) = (from >> shift & 0xFF, to >> shift & 0xFF);
        ((a * (255 - amount) + b * amount + 127) / 255) << shift
    };
    channel(16) | channel(8) | channel(0)
}

/// The tray icon: a white অ on green, or a white A on grey.
pub fn mode_icon(size: i32, bangla: bool) -> HICON {
    let mut canvas = mode_image(size, bangla);
    canvas.pixels();
    unsafe {
        // Ignored, as the colours carry their own transparency, but required.
        let mask = CreateBitmap(size, size, 1, 1, null());
        let info = ICONINFO { fIcon: 1, xHotspot: 0, yHotspot: 0, hbmMask: mask, hbmColor: canvas.bitmap };
        let icon = CreateIconIndirect(&info);
        DeleteObject(mask);
        icon
    }
}

/// The picture of `mode_icon`, with opacity in the top byte.
fn mode_image(size: i32, bangla: bool) -> Canvas {
    let (letter, face, color) = if bangla { ("অ", w!("Nirmala UI"), GREEN) } else { ("A", w!("Segoe UI"), GREY) };
    // Draw the letter with room to spare, then centre what was drawn: the
    // font's own line box is far taller than the letter.
    let height = if bangla { size * 12 / 16 } else { size * 13 / 16 };
    let font = font(face, height, FW_BOLD, ANTIALIASED_QUALITY);
    let room = 2 * size;
    let mut glyph = Canvas::new(room, room);
    glyph.text(font, letter, RECT { left: 0, top: 0, right: room, bottom: room }, WHITE, DT_CENTER);
    unsafe { DeleteObject(font) };
    let glyph = glyph.pixels().to_vec();
    let ink = |x: i32, y: i32| {
        if (0..room).contains(&x) && (0..room).contains(&y) {
            glyph[(y * room + x) as usize] >> 8 & 0xFF
        } else {
            0
        }
    };
    let extent = |f: &dyn Fn(i32, i32) -> u32| {
        let used = |a: &i32| (0..room).any(|b| f(*a, b) > 64);
        (0..room).find(used).unwrap_or(0) + (0..room).rev().find(used).unwrap_or(0) + 1
    };
    // Twice the centre of the ink, minus the size, is twice the offset.
    let (dx, dy) = ((extent(&ink) - size) / 2, (extent(&|y, x| ink(x, y)) - size) / 2);

    let mut icon = Canvas::new(size, size);
    let square = RECT { left: 0, top: 0, right: size, bottom: size };
    for (i, pixel) in icon.pixels().iter_mut().enumerate() {
        let (x, y) = (i as i32 % size, i as i32 / size);
        let opacity = coverage(&square, size / 5, x, y);
        *pixel = opacity << 24 | mix(color, WHITE, ink(x + dx, y + dy));
    }
    icon
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::composer::Item;

    const NONE: SIZE = SIZE { cx: 0, cy: 0 };

    fn word(items: &[&str]) -> Panel {
        let items = items.iter().map(|t| Item { text: t.to_string(), completion: false }).collect();
        Panel::View(View::Word { roman: "kkh".into(), items, selected: 0 })
    }

    #[test]
    fn cells_fit_at_every_scale() {
        let next = Panel::View(View::Next(vec!["আমি".into(), "তোমাকে".into()]));
        for dpi in [96, 120, 144, 192, 288] {
            let style = Style::new(dpi);
            for panel in [&word(&["ক্ষ", "আন্তর্জাতিক"]), &next] {
                let layout = style.layout(panel, NONE);
                let mut previous = RECT::default();
                for c in &layout.cells {
                    assert!(c.left >= 0 && c.right <= layout.size.cx && c.bottom <= layout.size.cy);
                    assert!(c.top >= previous.bottom || c.left >= previous.right);
                    previous = *c;
                }
                assert!(layout.size.cy <= style.full_height());
            }
        }
    }

    #[test]
    fn never_shrinks_and_never_sprawls() {
        let style = Style::new(96);
        let big = style.layout(&word(&["আন্তর্জাতিকতাবাদ"; 7]), NONE).size;
        let small = style.layout(&word(&["ক"]), big).size;
        assert_eq!((small.cx, small.cy), (big.cx, big.cy));
        assert_eq!(style.layout(&word(&[&"ক".repeat(500)]), NONE).size.cx, MAX_WIDTH);
    }

    #[test]
    fn colours_are_the_theme_s() {
        let style = Style::new(96);
        let panel = word(&["আমি", "আমির"]);
        let layout = style.layout(&panel, NONE);
        let mut canvas = style.paint(&panel, &layout, &LIGHT, true, None);
        let width = layout.size.cx;
        let pixels = canvas.pixels();
        let at = |x: i32, y: i32| pixels[(y * width + x) as usize] & 0xFF_FFFF;
        let chosen = layout.cells[0];
        assert_eq!(at(0, 0), LIGHT.border);
        assert_eq!(at(2, 2), LIGHT.background);
        assert_eq!(at(chosen.right - 3, (chosen.top + chosen.bottom) / 2), LIGHT.accent);
    }

    #[test]
    fn conjuncts_are_shaped() {
        let style = Style::new(96);
        let apart: i32 = ["ক", "ষ"].iter().map(|t| style.width(style.word, t)).sum();
        assert!(style.width(style.word, "ক্ষ") < apart);
    }

    #[test]
    fn icon_has_a_letter_and_clear_corners() {
        for (size, bangla) in [(16, true), (16, false), (20, true), (32, true)] {
            let mut image = mode_image(size, bangla);
            let pixels = image.pixels();
            assert!(pixels[0] >> 24 < 128);
            let white = pixels.iter().filter(|&&p| p & 0xFF > 0xC0).count() as i32;
            assert!(white > size * size / 12 && white < size * size / 2, "{size} {bangla} {white}");
        }
    }
}
