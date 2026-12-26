//! Measuring and painting the popup and the tray icon. Text goes through GDI,
//! which shapes Bangla conjuncts; shapes are drawn here, with smooth edges.

use crate::composer::{Item, View};
use crate::theme::{colorref, Theme};
use std::ptr::{null, null_mut};
use std::sync::OnceLock;
use windows_sys::core::w;
use windows_sys::Win32::Foundation::{LPARAM, RECT, SIZE};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::WindowsAndMessaging::{CreateIconIndirect, HICON, ICONINFO};

/// 0xAARRGGBB, as it is in a bitmap. In a `Canvas` the colours are already
/// multiplied with the opacity in the top byte; everywhere else they are not.
pub type Color = u32;

const GREEN: Color = 0xFF0B_6B52;
const GREY: Color = 0xFF6B_7280;
const WHITE: Color = 0xFFFF_FFFF;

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
    /// The candidates are beside each other, without the header.
    pub strip: bool,
    header: RECT,
    pub cells: Vec<RECT>,
}

const PADDING: i32 = 4;
const HEADER: i32 = 31;
const ROW: i32 = 34;
const HINT_ROW: i32 = 32;
const NUMBER: i32 = 32;
/// The same in a strip, where every pixel counts.
const STRIP_NUMBER: i32 = 24;
const MARGIN: i32 = 12;
/// Corners of what is inside a window.
pub const RADIUS: i32 = 4;
/// The picture beside the name of the mode, and the space after it.
const BADGE: i32 = 20;
const BADGE_GAP: i32 = 8;
const MIN_WIDTH: i32 = 176;
const MAX_WIDTH: i32 = 420;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

pub fn installed(face: &str) -> bool {
    unsafe extern "system" fn found(_: *const LOGFONTW, _: *const TEXTMETRICW, _: u32, found: LPARAM) -> i32 {
        *(found as *mut bool) = true;
        0
    }
    let mut font = LOGFONTW { lfCharSet: DEFAULT_CHARSET, ..Default::default() };
    for (to, from) in font.lfFaceName.iter_mut().zip(face.encode_utf16()) {
        *to = from;
    }
    let mut any = false;
    unsafe {
        let dc = GetDC(null_mut());
        EnumFontFamiliesExW(dc, &font, Some(found), &raw mut any as LPARAM, 0);
        ReleaseDC(null_mut(), dc);
    }
    any
}

/// The font of Windows 11, or the one before it.
pub fn has_variable_font() -> bool {
    static HAS: OnceLock<bool> = OnceLock::new();
    *HAS.get_or_init(|| installed("Segoe UI Variable Text"))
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
        let latin = if has_variable_font() { w!("Segoe UI Variable Text") } else { w!("Segoe UI") };
        Style {
            dpi,
            dc: unsafe { CreateCompatibleDC(null_mut()) },
            word: make(w!("Nirmala UI"), 20, FW_NORMAL),
            hint: make(w!("Nirmala UI"), 17, FW_NORMAL),
            roman: make(latin, 14, FW_NORMAL),
            number: make(latin, 12, FW_NORMAL),
        }
    }

    pub fn px(&self, n: i32) -> i32 {
        (n * self.dpi + 48) / 96
    }

    /// The tallest a list of candidates gets.
    pub fn full_height(&self) -> i32 {
        self.px(2 * PADDING + HEADER + 7 * ROW)
    }

    pub fn strip_height(&self) -> i32 {
        self.px(2 * PADDING + ROW)
    }

    /// Candidates beside each other, no wider than `limit` together.
    pub fn strip(&self, items: &[Item], limit: i32) -> Layout {
        let pad = self.px(PADDING);
        let most = (limit - 2 * pad) / items.len().max(1) as i32;
        let mut layout = Layout { strip: true, ..Default::default() };
        let mut x = pad;
        for item in items {
            let width = self.px(STRIP_NUMBER) + self.width(self.word, &item.text) + self.px(MARGIN);
            let right = x + width.min(most);
            layout.cells.push(RECT { left: x, top: pad, right, bottom: pad + self.px(ROW) });
            x = right;
        }
        layout.size = SIZE { cx: x + pad, cy: self.strip_height() };
        layout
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
                let badge = self.px(BADGE) + self.px(BADGE_GAP);
                let right = pad + 2 * margin + badge + self.width(self.hint, mode_name(*bangla));
                layout.header = RECT { left: pad, top: pad, right, bottom: pad + height };
                layout.size = SIZE { cx: right + pad, cy: height + 2 * pad };
            }
            Panel::View(View::Hidden) => {}
        }
        layout
    }

    pub fn paint(&self, panel: &Panel, layout: &Layout, theme: &Theme, border: bool, hover: Option<usize>) -> Canvas {
        let all = RECT { left: 0, top: 0, right: layout.size.cx, bottom: layout.size.cy };
        let mut canvas = Canvas::new(all);
        canvas.fill(all, 0, theme.popup);
        if border {
            canvas.outline(all, 0, 1, theme.popup_border);
        }
        let radius = self.px(RADIUS);
        let margin = self.px(MARGIN);
        match panel {
            Panel::View(View::Word { roman, items, selected }) => {
                if !layout.strip {
                    let header = layout.header;
                    let line =
                        RECT { top: header.bottom - self.px(3), bottom: header.bottom - self.px(3) + 1, ..header };
                    canvas.text(
                        self.roman,
                        roman,
                        inset(RECT { bottom: line.top, ..header }, margin, 0),
                        theme.soft,
                        DT_LEFT,
                    );
                    canvas.fill(inset(line, self.px(4), 0), 0, theme.border);
                }
                let number_width = self.px(if layout.strip { STRIP_NUMBER } else { NUMBER });
                for (i, (item, cell)) in items.iter().zip(&layout.cells).enumerate() {
                    let cell = inset(*cell, 0, self.px(1));
                    let (text, number) = if i == *selected {
                        canvas.fill(cell, radius, theme.chosen);
                        // Not seen in a contrast theme, where the highlight is the accent.
                        let pill = if layout.strip {
                            inset(RECT { top: cell.bottom - self.px(3), ..cell }, self.px(8), 0)
                        } else {
                            inset(RECT { right: cell.left + self.px(3), ..cell }, 0, self.px(8))
                        };
                        canvas.fill(pill, self.px(3) / 2, theme.accent);
                        (theme.on_chosen, if theme.contrast { theme.on_chosen } else { theme.soft })
                    } else {
                        if hover == Some(i) {
                            canvas.hint(cell, radius, theme);
                        }
                        (if item.completion { theme.soft } else { theme.text }, theme.soft)
                    };
                    let split = cell.left + number_width;
                    canvas.text(self.number, &(i + 1).to_string(), RECT { right: split, ..cell }, number, DT_CENTER);
                    let word = RECT { left: split, right: cell.right - self.px(4), ..cell };
                    canvas.text(self.word, &item.text, word, text, DT_LEFT);
                }
            }
            Panel::View(View::Next(words)) => {
                for (i, (word, cell)) in words.iter().zip(&layout.cells).enumerate() {
                    let mut color = theme.soft;
                    if hover == Some(i) {
                        canvas.fill(*cell, radius, theme.chosen);
                        color = theme.on_chosen;
                    }
                    canvas.text(self.hint, word, *cell, color, DT_CENTER);
                }
            }
            Panel::Mode { bangla } => {
                let size = self.px(BADGE);
                let left = layout.header.left + margin;
                let top = (layout.header.top + layout.header.bottom - size) / 2;
                canvas.picture(&mut mode_image(size, *bangla), left, top);
                let name = RECT { left: left + size + self.px(BADGE_GAP), ..layout.header };
                canvas.text(self.hint, mode_name(*bangla), name, theme.text, DT_LEFT);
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

pub fn inset(r: RECT, x: i32, y: i32) -> RECT {
    RECT { left: r.left + x, top: r.top + y, right: r.right - x, bottom: r.bottom - y }
}

/// An off-screen picture of a part of a window. Everything that is drawn has the
/// coordinates of the window. It starts out transparent.
pub struct Canvas {
    pub dc: HDC,
    area: RECT,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    pixels: *mut Color,
}

impl Canvas {
    pub fn new(area: RECT) -> Canvas {
        let area = RECT { right: area.right.max(area.left + 1), bottom: area.bottom.max(area.top + 1), ..area };
        let header = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: area.right - area.left,
            // Negative: the first row is the top one.
            biHeight: area.top - area.bottom,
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
            SetViewportOrgEx(dc, -area.left, -area.top, null_mut());
            Canvas { dc, area, bitmap, previous, pixels: pixels.cast() }
        }
    }

    pub fn area(&self) -> RECT {
        self.area
    }

    fn width(&self) -> i32 {
        self.area.right - self.area.left
    }

    pub fn pixels(&mut self) -> &mut [Color] {
        if self.pixels.is_null() {
            return &mut [];
        }
        unsafe {
            // Text drawn so far may still be on its way.
            GdiFlush();
            std::slice::from_raw_parts_mut(self.pixels, (self.width() * (self.area.bottom - self.area.top)) as usize)
        }
    }

    /// Lay `color` over the pixels of `r`, each as much as `amount` says, 0 to 255.
    fn cover(&mut self, r: RECT, color: Color, amount: impl Fn(i32, i32) -> u32) {
        let (area, width) = (self.area, self.width());
        let pixels = self.pixels();
        if pixels.is_empty() {
            return;
        }
        let opacity = color >> 24;
        let (left, right) = (r.left.max(area.left), r.right.min(area.right));
        if left >= right {
            return;
        }
        for y in r.top.max(area.top)..r.bottom.min(area.bottom) {
            let row = (y - area.top) as usize * width as usize;
            let row = &mut pixels[row + (left - area.left) as usize..row + (right - area.left) as usize];
            for (x, pixel) in (left..).zip(row) {
                *pixel = match (amount(x, y) * opacity + 127) / 255 {
                    0 => continue,
                    255 => color,
                    amount => mix(*pixel, color, amount),
                };
            }
        }
    }

    pub fn fill(&mut self, r: RECT, radius: i32, color: Color) {
        let round = radius.min((r.bottom - r.top) / 2).max(0);
        for corners in [RECT { bottom: r.top + round, ..r }, RECT { top: r.bottom - round, ..r }] {
            self.cover(corners, color, |x, y| coverage(&r, radius, x, y));
        }
        // Most of it, and in a large window that is a lot.
        self.cover(inset(r, 0, round), color, |_, _| 255);
    }

    /// The edge of `r`, on its inside.
    pub fn outline(&mut self, r: RECT, radius: i32, thickness: i32, color: Color) {
        let inner = inset(r, thickness, thickness);
        let inner_radius = (radius - thickness).max(0);
        let round = radius.max(thickness).min((r.bottom - r.top) / 2);
        let sides = inset(r, 0, round);
        for part in [
            RECT { bottom: r.top + round, ..r },
            RECT { top: r.bottom - round, ..r },
            RECT { right: r.left + thickness, ..sides },
            RECT { left: r.right - thickness, ..sides },
        ] {
            self.cover(part, color, |x, y| {
                coverage(&r, radius, x, y).saturating_sub(coverage(&inner, inner_radius, x, y))
            });
        }
    }

    /// The lower edge of `r` only, which follows the corners a little.
    pub fn underline(&mut self, r: RECT, radius: i32, thickness: i32, color: Color) {
        let above = RECT { top: r.top - r.bottom, bottom: r.bottom - thickness, ..r };
        let below = RECT { top: r.bottom - radius.max(thickness), ..r };
        self.cover(below, color, |x, y| coverage(&r, radius, x, y).saturating_sub(coverage(&above, radius, x, y)));
    }

    /// The mouse is over `r`.
    pub fn hint(&mut self, r: RECT, radius: i32, theme: &Theme) {
        self.fill(r, radius, theme.faint);
        if theme.contrast {
            self.outline(r, radius, 1, theme.chosen);
        }
    }

    /// What is beside the round corners of `r`.
    pub fn corners(&mut self, r: RECT, radius: i32, color: Color) {
        self.cover(r, color, |x, y| 255 - coverage(&r, radius, x, y));
    }

    fn picture(&mut self, picture: &mut Canvas, left: i32, top: i32) {
        let width = picture.width();
        let from = picture.pixels();
        let to = RECT { left, top, right: left + width, bottom: top + from.len() as i32 / width };
        for y in to.top..to.bottom {
            for x in to.left..to.right {
                let color = from[((y - top) * width + x - left) as usize];
                self.cover(RECT { left: x, top: y, right: x + 1, bottom: y + 1 }, color, |_, _| 255);
            }
        }
    }

    /// One line of text, in the middle of `r` from top to bottom. What is below it
    /// must be opaque, and the window must not be see-through there.
    pub fn text(&mut self, font: HFONT, text: &str, r: RECT, color: Color, format: DRAW_TEXT_FORMAT) {
        self.label(font, text, r, color, format | DT_NOPREFIX);
    }

    /// `text`, but & marks the access key.
    pub fn label(&mut self, font: HFONT, text: &str, mut r: RECT, color: Color, format: DRAW_TEXT_FORMAT) {
        // Windows looks at the first character even if there is none.
        if text.is_empty() {
            return;
        }
        let text = wide(text);
        unsafe {
            SelectObject(self.dc, font);
            SetBkMode(self.dc, TRANSPARENT as i32);
            SetTextColor(self.dc, colorref(color));
            let format = format | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS;
            DrawTextW(self.dc, text.as_ptr(), text.len() as i32, &mut r, format);
        }
    }

    /// `text` where the window may be see-through. GDI knows nothing of opacity,
    /// so this uses what it draws as a stencil.
    pub fn ink(&mut self, font: HFONT, text: &str, r: RECT, color: Color, format: DRAW_TEXT_FORMAT) {
        let mut stencil = Canvas::new(r);
        let width = stencil.width();
        stencil.text(font, text, r, WHITE, format);
        let stencil = stencil.pixels();
        self.cover(r, color, |x, y| stencil[((y - r.top) * width + x - r.left) as usize] >> 8 & 0xFF);
    }

    pub fn show(&self, dc: HDC) {
        let RECT { left, top, right, bottom } = self.area;
        unsafe { BitBlt(dc, left, top, right - left, bottom - top, self.dc, left, top, SRCCOPY) };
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

/// Lay `amount` of an opaque `to` over `from`.
fn mix(from: Color, to: Color, amount: u32) -> Color {
    let channel = |shift: u32, b: u32| {
        let a = from >> shift & 0xFF;
        ((a * (255 - amount) + b * amount + 127) / 255) << shift
    };
    channel(24, 0xFF) | channel(16, to >> 16 & 0xFF) | channel(8, to >> 8 & 0xFF) | channel(0, to & 0xFF)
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
    let mut glyph = Canvas::new(RECT { left: 0, top: 0, right: room, bottom: room });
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

    let square = RECT { left: 0, top: 0, right: size, bottom: size };
    let mut icon = Canvas::new(square);
    for (i, pixel) in icon.pixels().iter_mut().enumerate() {
        let (x, y) = (i as i32 % size, i as i32 / size);
        let opacity = coverage(&square, size / 5, x, y);
        *pixel = opacity << 24 | mix(color, WHITE, ink(x + dx, y + dy)) & 0xFF_FFFF;
    }
    icon
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn a_strip_is_one_row_and_keeps_its_limit() {
        let style = Style::new(144);
        let items = |text: &str| vec![Item { text: text.into(), completion: false }; 7];
        for (text, limit) in [("আমি", 2000), ("আন্তর্জাতিকতাবাদ", 900)] {
            let layout = style.strip(&items(text), limit);
            assert_eq!(layout.cells.len(), 7);
            assert!(layout.size.cx <= limit && layout.size.cy == style.strip_height());
            assert!(layout.cells.windows(2).all(|c| c[0].right == c[1].left && c[0].top == c[1].top));
            assert!(layout.cells.iter().all(|c| c.right <= layout.size.cx && c.bottom <= layout.size.cy));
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
        for theme in [Theme::new(false, 0xFF00_67C0), Theme::new(true, 0xFF4C_C2FF)] {
            let mut canvas = style.paint(&panel, &layout, &theme, true, None);
            let width = layout.size.cx;
            let pixels = canvas.pixels();
            let at = |x: i32, y: i32| pixels[(y * width + x) as usize] | 0xFF00_0000;
            let chosen = layout.cells[0];
            let middle = (chosen.top + chosen.bottom) / 2;
            assert_eq!(at(0, 0), theme.popup_border);
            assert_eq!(at(2, 2), theme.popup);
            assert_eq!(at(chosen.left + 1, middle), theme.accent);
            assert_eq!(at(chosen.right - 3, middle), mix(theme.popup, theme.chosen, theme.chosen >> 24));
            assert_eq!(at(chosen.right - 3, middle + ROW), theme.popup);
        }
    }

    #[test]
    fn a_canvas_is_a_part_of_the_window() {
        let red = 0xFFFF_0000;
        let mut canvas = Canvas::new(RECT { left: 10, top: 20, right: 14, bottom: 23 });
        canvas.fill(RECT { left: 0, top: 21, right: 12, bottom: 99 }, 0, red);
        canvas.fill(RECT { left: 50, top: 50, right: 60, bottom: 60 }, 0, red);
        assert_eq!(canvas.pixels(), [0, 0, 0, 0, red, red, 0, 0, red, red, 0, 0]);
        // Half of white on nothing is half a pixel, not a grey one.
        let mut canvas = Canvas::new(RECT { left: 0, top: 0, right: 1, bottom: 1 });
        canvas.fill(RECT { left: 0, top: 0, right: 1, bottom: 1 }, 0, 0x80FF_FFFF);
        assert_eq!(canvas.pixels(), [0x8080_8080]);
    }

    /// The short cuts change nothing.
    #[test]
    fn edges_are_where_they_should_be() {
        let all = RECT { left: 0, top: 0, right: 40, bottom: 30 };
        for (r, radius) in [(inset(all, 3, 4), 4), (inset(all, 2, 14), 5), (all, 8), (inset(all, 5, 5), 0)] {
            let at = |i: usize| (i as i32 % 40, i as i32 / 40);
            let mut filled = Canvas::new(all);
            filled.fill(r, radius, WHITE);
            for (i, pixel) in filled.pixels().iter().enumerate() {
                assert_eq!(pixel >> 24, coverage(&r, radius, at(i).0, at(i).1), "{:?} of {radius}", at(i));
            }
            let mut line = Canvas::new(all);
            line.outline(r, radius, 1, WHITE);
            let inner = inset(r, 1, 1);
            for (i, pixel) in line.pixels().iter().enumerate() {
                let (x, y) = at(i);
                let wanted = coverage(&r, radius, x, y).saturating_sub(coverage(&inner, (radius - 1).max(0), x, y));
                assert_eq!(pixel >> 24, wanted, "{x} {y} of {radius}");
            }
        }
    }

    #[test]
    fn ink_has_opacity() {
        let r = RECT { left: 5, top: 5, right: 45, bottom: 35 };
        let style = Style::new(96);
        let mut canvas = Canvas::new(r);
        canvas.ink(style.word, "ক", r, 0xFF10_2030, DT_CENTER);
        let pixels = canvas.pixels();
        assert!(pixels.contains(&0xFF10_2030) && pixels[0] == 0);
        assert!(pixels.iter().all(|p| p & 0xFF <= p >> 24), "more colour than there is opacity");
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
