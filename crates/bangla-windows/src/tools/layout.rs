//! The controls of the window: how they are made, and where they are.

use super::look::{copies_result, Kind, INSET};
use super::*;
use crate::draw::{has_variable_font, installed};
use windows_sys::Win32::UI::HiDpi::SystemParametersInfoForDpi;

const MARGIN: i32 = 20;
/// In a window that is not large.
const SMALL_MARGIN: i32 = 12;
const GAP: i32 = 8;
const BUTTON: i32 = 32;
/// One line of the larger text, with its frame.
const LINE: i32 = 34;
/// Between a frame and what is in it.
const EDGE: i32 = 2;
/// The names beside the results.
const NAMES: i32 = 124;
/// The list of pages: with names, and with pictures only.
const PANE: i32 = 172;
const NARROW_PANE: i32 = 48;
const PAGE_NAME: i32 = 40;
/// Below this width of the window there are only pictures, and below this height no
/// heading and smaller margins.
const NARROW: i32 = 700;
const LOW: i32 = 560;
/// In a static control, & is only a character.
const SS_NOPREFIX: u32 = 0x80;
const FIRST_SIZE: (i32, i32) = (920, 680);
const LEAST_SIZE: (i32, i32) = (600, 490);

/// Everything there is, in the order of the Tab key. A label comes right before
/// what it names, which is how screen readers find it.
pub(super) fn controls(window: HWND) -> Vec<(i32, HWND)> {
    let mut all = Vec::new();
    let mut add = |id: i32, class: PCWSTR, text: &str, style: u32, edge: u32| unsafe {
        let instance = GetModuleHandleW(null());
        // Shown by `lay_out`, with the rest of the page.
        let style = WS_CHILD | WS_CLIPSIBLINGS | style;
        let text = wide(text);
        let control =
            CreateWindowExW(edge, class, text.as_ptr(), style, 0, 0, 0, 0, window, id as HMENU, instance, null());
        all.push((id, control));
    };
    const STATIC: PCWSTR = w!("STATIC");
    const BUTTON: PCWSTR = w!("BUTTON");
    const EDIT: PCWSTR = w!("EDIT");
    const NOTE: u32 = SS_NOPREFIX;
    const PUSH: u32 = WS_TABSTOP | BS_PUSHBUTTON as u32;
    const CHOICE: u32 = BS_AUTORADIOBUTTON as u32;
    const FIRST_CHOICE: u32 = CHOICE | WS_GROUP | WS_TABSTOP;
    const LONG_TEXT: u32 =
        WS_TABSTOP | WS_VSCROLL | (ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN | ES_NOHIDESEL) as u32;
    const READ_ONLY: u32 = ES_READONLY as u32;
    const RESULT: u32 = WS_TABSTOP | (ES_MULTILINE | ES_AUTOVSCROLL | ES_READONLY) as u32;

    let nav = (LBS_NOTIFY | LBS_OWNERDRAWFIXED | LBS_HASSTRINGS | LBS_NOINTEGRALHEIGHT) as u32;
    add(id::NAV, w!("LISTBOX"), "Tools", WS_TABSTOP | nav, 0);

    add(id::TO_UNICODE, BUTTON, "Bijoy to &Unicode", FIRST_CHOICE, 0);
    add(id::TO_BIJOY, BUTTON, "Unicode to Bi&joy", CHOICE, 0);
    add(id::NEWER, BUTTON, "&Newer fonts", FIRST_CHOICE, 0);
    add(id::OLDER, BUTTON, "&Older fonts", CHOICE, 0);
    let fonts = "Newer is for SutonnyMJ of Bijoy 52 and later. If ক্ষ or ন্ত come out wrong in your font, take older.";
    add(id::FONTS_NOTE, STATIC, fonts, NOTE | WS_GROUP, 0);
    add(id::BIJOY_LABEL, STATIC, BIJOY_INPUT, 0, 0);
    add(id::BIJOY_IN, EDIT, "", LONG_TEXT, 0);
    add(id::BIJOY_OUT_LABEL, STATIC, "&Result", 0, 0);
    add(id::BIJOY_OUT, EDIT, "", LONG_TEXT | READ_ONLY, 0);
    add(id::BIJOY_NOTE, STATIC, "", NOTE, 0);
    add(id::BIJOY_SAID, STATIC, "", NOTE, 0);
    add(id::BIJOY_COPY, BUTTON, "&Copy result", PUSH, 0);
    add(id::BIJOY_SWAP, BUTTON, "&Swap: go on with the result", PUSH, 0);
    add(id::BIJOY_CLEAR, BUTTON, "C&lear", PUSH, 0);

    add(id::BANGLISH_LABEL, STATIC, "Bangla in &English letters, such as ami valo achi", 0, 0);
    add(id::BANGLISH_IN, EDIT, "", LONG_TEXT, 0);
    add(id::BANGLISH_OUT_LABEL, STATIC, "&Result", 0, 0);
    add(id::BANGLISH_OUT, EDIT, "", LONG_TEXT | READ_ONLY, 0);
    add(id::BANGLISH_NOTE, STATIC, "", NOTE, 0);
    add(id::BANGLISH_SAID, STATIC, "", NOTE, 0);
    add(id::BANGLISH_COPY, BUTTON, "&Copy result", PUSH, 0);
    add(id::BANGLISH_CLEAR, BUTTON, "C&lear", PUSH, 0);

    add(id::FIX_LABEL, STATIC, "Bangla &text", 0, 0);
    add(id::FIX_TEXT, EDIT, "", LONG_TEXT, 0);
    add(id::FIX_NOTE, STATIC, "", NOTE, 0);
    let list = WS_TABSTOP | LVS_REPORT | LVS_SHOWSELALWAYS | LVS_NOSORTHEADER;
    add(id::FIX_LIST, WC_LISTVIEWW, "", list, 0);
    add(id::FIX_SAID, STATIC, "", NOTE, 0);
    add(id::FIX_APPLY, BUTTON, "", PUSH, 0);
    add(id::FIX_COPY, BUTTON, "&Copy text", PUSH, 0);
    add(id::FIX_CLEAR, BUTTON, "C&lear", PUSH, 0);

    let results = |add: &mut dyn FnMut(i32, PCWSTR, &str, u32, u32), first: i32, names: [&str; 4]| {
        for (at, name) in (first..).step_by(3).zip(names) {
            add(at, STATIC, name, NOTE, 0);
            add(at + 1, EDIT, "", RESULT, 0);
            add(at + 2, BUTTON, "Copy", PUSH, 0);
        }
    };
    add(id::NUMBER_LABEL, STATIC, "&Number", 0, 0);
    add(id::NUMBER, EDIT, "", WS_TABSTOP | ES_AUTOHSCROLL as u32, 0);
    add(id::NUMBER_NOTE, STATIC, "", NOTE, 0);
    add(id::LOKKHO, BUTTON, "লক্ষ", FIRST_CHOICE, 0);
    add(id::LAKH, BUTTON, "লাখ", CHOICE, 0);
    results(&mut add, id::NUMBER_RESULTS, NUMBER_RESULTS);
    add(id::CHEQUE_NOTE, STATIC, "On a cheque the words count, so compare them with the figure.", NOTE | WS_GROUP, 0);
    add(id::DIGITS_LABEL, STATIC, "Digits of a whole &text. Everything else in it stays as it is.", 0, 0);
    add(id::DIGITS, EDIT, "", LONG_TEXT, 0);
    add(id::NUMBERS_SAID, STATIC, "", NOTE, 0);
    add(id::DIGITS_BANGLA, BUTTON, "To &Bangla digits", PUSH, 0);
    add(id::DIGITS_ENGLISH, BUTTON, "To &English digits", PUSH, 0);
    add(id::DIGITS_COPY, BUTTON, "&Copy text", PUSH, 0);

    add(id::DATE_LABEL, STATIC, "&Date", 0, 0);
    add(id::DATE, DATETIMEPICK_CLASSW, "", WS_TABSTOP | DTS_SHORTDATECENTURYFORMAT, 0);
    add(id::TODAY, BUTTON, "&Today", PUSH, 0);
    results(&mut add, id::DATE_RESULTS, DATE_RESULTS);
    add(id::DATE_NOTE, STATIC, "", NOTE, 0);
    let calendar = "This is the calendar of Bangladesh. In West Bengal the date can be a day or two apart.";
    add(id::CALENDAR_NOTE, STATIC, calendar, NOTE, 0);
    add(id::DATE_SAID, STATIC, "", NOTE, 0);
    all
}

thread_local! {
    static ASKED: Cell<bool> = const { Cell::new(false) };
}

/// Where words begin and end for a text box. Its own idea is that a Bangla word
/// can be broken after every syllable.
pub(super) unsafe extern "system" fn word_break(text: *const u16, at: i32, length: i32, code: i32) -> i32 {
    if text.is_null() || length <= 0 {
        return 0;
    }
    let text = std::slice::from_raw_parts(text, length as usize);
    let asked = ASKED.replace(code == WB_ISDELIMITER);
    word_edge(text, at.max(0) as usize, code, asked) as i32
}

/// Looks at no more than this in either direction. It is called for every line, and
/// a text without any spaces would take forever.
const LONGEST_WORD: usize = 200;

/// The box moves the caret with these answers too, and asks the same question for
/// different ends: for Ctrl+Right, `WB_LEFT` at the start of a word means that
/// word, and for Ctrl+Left the one before. Only in the first case does it ask for
/// a delimiter right before, which is what `asked` says.
fn word_edge(text: &[u16], at: usize, code: i32, asked: bool) -> usize {
    let unit = |i: usize| text[i];
    let ends_line = |i: usize| matches!(unit(i), 0x0A | 0x0D);
    let is_space = |i: usize| matches!(unit(i), 0x20 | 0x09);
    // A line end is a word of its own, so that selecting the last word of a line
    // does not take the line end with it.
    let starts = |i: usize| {
        i == 0
            || i >= text.len()
            || if ends_line(i) {
                !(unit(i) == 0x0A && unit(i - 1) == 0x0D)
            } else {
                ends_line(i - 1) || is_space(i - 1) && !is_space(i)
            }
    };
    let mut at = at.min(text.len());
    let (first, last) = (at.saturating_sub(LONGEST_WORD), (at + LONGEST_WORD).min(text.len()));
    match code {
        WB_ISDELIMITER => return 0,
        WB_LEFT if at > 0 && !(asked && starts(at)) => {
            at -= 1;
            while at > first && !starts(at) {
                at -= 1;
            }
        }
        WB_LEFT => {}
        _ => {
            while at < last && !starts(at) {
                at += 1;
            }
        }
    }
    at
}

/// In lowercase.
pub(super) fn class_of(window: HWND) -> String {
    let mut name = [0u16; 64];
    let n = unsafe { GetClassNameW(window, name.as_mut_ptr(), name.len() as i32) };
    String::from_utf16_lossy(&name[..n as usize]).to_ascii_lowercase()
}

/// The names of the pages, for when there is room for their pictures only, and of
/// the buttons without a text.
pub(super) fn tips(window: HWND) -> HWND {
    unsafe {
        let style = WS_POPUP | TTS_ALWAYSTIP | TTS_NOPREFIX;
        let instance = GetModuleHandleW(null());
        CreateWindowExW(
            WS_EX_TOPMOST,
            TOOLTIPS_CLASSW,
            null(),
            style,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            window,
            null_mut(),
            instance,
            null(),
        )
    }
}

/// The text boxes that may need a scroll bar.
pub(super) fn is_long_text(id: i32) -> bool {
    let boxes = [id::BIJOY_IN, id::BIJOY_OUT, id::BANGLISH_IN, id::BANGLISH_OUT, id::FIX_TEXT, id::DIGITS];
    boxes.contains(&id)
}

fn message_font(dpi: i32) -> LOGFONTW {
    let mut metrics = NONCLIENTMETRICSW { cbSize: size_of::<NONCLIENTMETRICSW>() as u32, ..Default::default() };
    let size = metrics.cbSize;
    unsafe { SystemParametersInfoForDpi(SPI_GETNONCLIENTMETRICS, size, (&raw mut metrics).cast(), 0, dpi as u32) };
    metrics.lfMessageFont
}

/// What the user has set for the size of texts, in percent. The text in messages
/// follows it, and is 12 pixels high if nothing was set. No more than what lets the
/// smallest window fit on the screen.
pub(super) fn text_scale(window: HWND, dpi: i32) -> i32 {
    let work = work_area(window);
    let fits = |room: i32, least: i32| room * 9600 / (least * dpi);
    let most = fits(work.right - work.left, LEAST_SIZE.0).min(fits(work.bottom - work.top, LEAST_SIZE.1));
    // Rounded, as heights are whole pixels.
    let set = (message_font(dpi).lfHeight.abs() * 9600 / (12 * dpi) + 2) / 5 * 5;
    set.clamp(80, most.max(100))
}

/// Sizes are those of Windows 11.
pub(super) fn fonts(dpi: i32, scale: i32) -> UiFonts {
    let plain = message_font(dpi);
    let make = |face: &str, size: i32, weight: u32, quality: FONT_QUALITY| {
        let mut font = LOGFONTW { lfHeight: -((size * dpi * scale + 4800) / 9600), ..plain };
        font.lfWeight = weight as i32;
        font.lfQuality = quality;
        if !face.is_empty() {
            // The message font may be made for one script, and these are not.
            font.lfCharSet = DEFAULT_CHARSET;
            font.lfFaceName = [0; 32];
            for (to, from) in font.lfFaceName.iter_mut().zip(face.encode_utf16()) {
                *to = from;
            }
        }
        unsafe { CreateFontIndirectW(&font) }
    };
    // Whoever chose another font keeps it.
    let is_usual = String::from_utf16_lossy(&plain.lfFaceName).trim_end_matches('\0') == "Segoe UI";
    let (body, display) = match is_usual && has_variable_font() {
        true => ("Segoe UI Variable Text", "Segoe UI Variable Display"),
        false => ("", ""),
    };
    let icons = if installed("Segoe Fluent Icons") { "Segoe Fluent Icons" } else { "Segoe MDL2 Assets" };
    let text = "Nirmala UI";
    let normal = plain.lfWeight as u32;
    UiFonts {
        plain: make(body, 14, normal, plain.lfQuality),
        smooth: make(body, 14, normal, ANTIALIASED_QUALITY),
        strong: make(body, 14, FW_SEMIBOLD, plain.lfQuality),
        title: make(display, 24, FW_SEMIBOLD, plain.lfQuality),
        icons: make(icons, 16, FW_NORMAL, ANTIALIASED_QUALITY),
        small_icons: make(icons, 12, FW_NORMAL, ANTIALIASED_QUALITY),
        text: make(text, 17, normal, plain.lfQuality),
        // Its letters are small.
        bijoy: match installed("SutonnyMJ") {
            true => make("SutonnyMJ", 21, normal, plain.lfQuality),
            false => make(text, 17, normal, plain.lfQuality),
        },
    }
}

/// The part of the screen that the window is on.
fn work_area(window: HWND) -> RECT {
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe { GetMonitorInfoW(MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST), &mut info) };
    info.rcWork
}

pub(super) fn first_size(ui: &Ui) {
    let mut now = RECT::default();
    unsafe { GetWindowRect(ui.window, &mut now) };
    let work = work_area(ui.window);
    let width = ui.px(FIRST_SIZE.0).min(work.right - work.left);
    let height = ui.px(FIRST_SIZE.1).min(work.bottom - work.top);
    let x = now.left.min(work.right - width).max(work.left);
    let y = now.top.min(work.bottom - height).max(work.top);
    unsafe { SetWindowPos(ui.window, null_mut(), x, y, width, height, SWP_NOZORDER | SWP_NOACTIVATE) };
}

pub(super) fn limit(ui: &Ui, info: &mut MINMAXINFO) {
    let work = work_area(ui.window);
    info.ptMinTrackSize = POINT {
        x: ui.px(LEAST_SIZE.0).min(work.right - work.left),
        y: ui.px(LEAST_SIZE.1).min(work.bottom - work.top),
    };
}

impl Ui {
    pub(super) fn px(&self, n: i32) -> i32 {
        (n * self.dpi.get() * self.scale.get() + 4800) / 9600
    }

    pub(super) fn give_fonts(&self) {
        let fonts = self.fonts.get();
        for &(id, control) in &self.controls {
            let class = class_of(control);
            let font = match id {
                id::BIJOY_OUT if self.is_checked(id::TO_BIJOY) => fonts.bijoy,
                id::LOKKHO | id::LAKH => fonts.text,
                // Colours at the edges of the letters would get lost (`look`).
                id::DATE => fonts.smooth,
                _ if class == "edit" => fonts.text,
                _ => fonts.plain,
            };
            unsafe { SendMessageW(control, WM_SETFONT, font as WPARAM, 1) };
        }
        unsafe { SendMessageW(self.tips, WM_SETFONT, fonts.plain as WPARAM, 0) };
        self.send(id::NAV, LB_SETITEMHEIGHT, 0, self.px(PAGE_NAME) as LPARAM);
        self.space_rows();
    }

    /// The window has come to a screen with another scale, or the user wants texts
    /// of another size.
    pub(super) fn rescale(&self, dpi: i32, scale: i32, suggested: &RECT) {
        self.dpi.set(dpi);
        self.scale.set(scale);
        let old = self.fonts.replace(fonts(dpi, scale));
        self.give_fonts();
        unsafe {
            old.delete();
            let r = suggested;
            let flags = SWP_NOZORDER | SWP_NOACTIVATE;
            SetWindowPos(self.window, null_mut(), r.left, r.top, r.right - r.left, r.bottom - r.top, flags);
        }
        self.lay_out();
    }

    /// Put the controls of the page where they belong, and hide the others.
    pub(super) fn lay_out(&self) {
        let mut inside = RECT::default();
        unsafe { GetClientRect(self.window, &mut inside) };
        let is_low = inside.bottom < self.px(LOW);
        let margin = self.px(if is_low || self.is_narrow() { SMALL_MARGIN } else { MARGIN });
        let pane = self.px(if self.is_narrow() { NARROW_PANE } else { PANE });
        let had_pane = self.pane.replace(pane);
        let mut p = Placer {
            ui: self,
            left: pane + margin,
            top: margin,
            right: inside.right - margin,
            bottom: inside.bottom - margin,
            placed: HashMap::new(),
            frames: Vec::new(),
        };
        let above = self.px(4);
        p.put(id::NAV, 0, above, pane, self.px(PAGE_NAME) * PAGES.len() as i32);
        let mut heading = None;
        if !is_low {
            let height = self.px(32);
            heading = Some(RECT { left: p.left, top: p.top - self.px(4), right: p.right, bottom: p.top + height });
            p.top += height + self.px(12);
        }
        match self.page.get() {
            0 => p.bijoy(),
            1 => p.banglish(),
            FIX_PAGE => p.fix(),
            3 => p.numbers(),
            _ => p.date(),
        }
        let (placed, frames) = (p.placed, p.frames);
        self.heading.set(heading);
        *self.frames.borrow_mut() = frames;
        if had_pane != pane {
            self.dress_frame();
        }
        // First what goes, so that nothing is ever on top of something else.
        for &(id, control) in &self.controls {
            if !placed.contains_key(&id) {
                unsafe {
                    ShowWindow(control, SW_HIDE);
                    EnableWindow(control, 0);
                }
            }
        }
        for &(id, control) in &self.controls {
            let Some(r) = placed.get(&id) else { continue };
            let (width, height) = ((r.right - r.left).max(0), (r.bottom - r.top).max(0));
            unsafe {
                EnableWindow(control, !self.idle.borrow().contains(&id) as i32);
                let mut old = RECT::default();
                GetClientRect(control, &mut old);
                let mut flags = SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW;
                // A label would keep its old lines.
                if (old.right, old.bottom) != (width, height) && class_of(control) == "static" {
                    flags |= SWP_NOCOPYBITS;
                }
                SetWindowPos(control, null_mut(), r.left, r.top, width, height, flags);
            }
        }
        for id in placed.keys().copied().filter(|&id| is_long_text(id)) {
            self.fit_scroll_bar(id);
        }
        if self.page.get() == FIX_PAGE {
            self.fit_columns();
        }
        self.name_pictures(&placed);
        // Frames and corners are painted by the window, below everything.
        unsafe { InvalidateRect(self.window, null(), 0) };
    }

    /// Whether the pages have pictures only.
    pub(super) fn is_narrow(&self) -> bool {
        let mut inside = RECT::default();
        unsafe { GetClientRect(self.window, &mut inside) };
        inside.right < self.px(NARROW)
    }

    /// Show a scroll bar only if there is something to scroll.
    pub(super) fn fit_scroll_bar(&self, id: i32) {
        let control = self.control(id);
        let mut inside = RECT::default();
        self.send(id, EM_GETRECT, 0, &raw mut inside as LPARAM);
        let line = self.line_height(control);
        let fits = self.send(id, EM_GETLINECOUNT, 0, 0) as i32 * line <= inside.bottom - inside.top;
        let has = unsafe { GetWindowLongW(control, GWL_STYLE) as u32 & WS_VSCROLL != 0 };
        // Changing it breaks the lines anew. They may need the bar only because it
        // takes some of their width, and then it stays.
        if fits == has {
            unsafe { ShowScrollBar(control, SB_VERT, !fits as i32) };
        }
    }

    /// Change the text of a box. If the new one may be long, the scroll bar is there
    /// already: if it came later, all lines would be broken twice, and that takes
    /// seconds.
    pub(super) fn change_long_text(&self, id: i32, may_be_long: bool, change: impl FnOnce()) {
        self.replacing.set(true);
        if may_be_long {
            unsafe { ShowScrollBar(self.control(id), SB_VERT, 1) };
        }
        change();
        self.replacing.set(false);
        self.fit_scroll_bar(id);
    }

    fn line_height(&self, control: HWND) -> i32 {
        let mut metrics = TEXTMETRICW::default();
        unsafe {
            let dc = GetDC(control);
            let old = SelectObject(dc, SendMessageW(control, WM_GETFONT, 0, 0) as HGDIOBJ);
            GetTextMetricsW(dc, &mut metrics);
            SelectObject(dc, old);
            ReleaseDC(control, dc);
        }
        metrics.tmHeight
    }

    fn name_pictures(&self, placed: &HashMap<i32, RECT>) {
        let tell = |message: u32, tool: &TTTOOLINFOW| unsafe {
            SendMessageW(self.tips, message, 0, (&raw const *tool) as LPARAM);
        };
        let add = |control: i32, number: usize, name: &str, rect: RECT, wanted: bool| {
            let mut name = wide(name);
            let tool = TTTOOLINFOW {
                cbSize: size_of::<TTTOOLINFOW>() as u32,
                uFlags: TTF_SUBCLASS,
                hwnd: self.control(control),
                uId: number,
                rect,
                lpszText: name.as_mut_ptr(),
                ..Default::default()
            };
            tell(TTM_DELTOOLW, &tool);
            if wanted {
                tell(TTM_ADDTOOLW, &tool);
            }
        };
        let row = self.px(PAGE_NAME);
        for (i, name) in PAGES.into_iter().enumerate() {
            let top = row * i as i32;
            let r = RECT { left: 0, top, right: self.px(NARROW_PANE), bottom: top + row };
            add(id::NAV, i, name, r, self.is_narrow());
        }
        for (&id, r) in placed.iter().filter(|(&id, _)| copies_result(id)) {
            let r = RECT { left: 0, top: 0, right: r.right - r.left, bottom: r.bottom - r.top };
            add(id, 0, "Copy", r, true);
        }
    }

    pub(super) fn fit_columns(&self) {
        let mut inside = RECT::default();
        unsafe { GetClientRect(self.control(id::FIX_LIST), &mut inside) };
        let times = self.px(60);
        let rest = (inside.right - times).max(0);
        for (i, width) in [rest * 27 / 100, rest * 17 / 100, rest * 33 / 100, rest * 23 / 100, times].iter().enumerate()
        {
            if self.send(id::FIX_LIST, LVM_GETCOLUMNWIDTH, i, 0) != *width as LRESULT {
                self.send(id::FIX_LIST, LVM_SETCOLUMNWIDTH, i, *width as LPARAM);
            }
        }
    }

    /// How large the text of a control is in lines of `width`.
    fn measure(&self, id: i32, width: i32) -> (i32, i32) {
        let text = wide(&self.text(id));
        let control = self.control(id);
        let mut r = RECT { left: 0, top: 0, right: width, bottom: 0 };
        unsafe {
            let prefix = if GetWindowLongW(control, GWL_STYLE) as u32 & SS_NOPREFIX != 0 { DT_NOPREFIX } else { 0 };
            let dc = GetDC(control);
            let old = SelectObject(dc, SendMessageW(control, WM_GETFONT, 0, 0) as HGDIOBJ);
            DrawTextW(dc, text.as_ptr(), -1, &mut r, DT_CALCRECT | DT_WORDBREAK | DT_EXPANDTABS | prefix);
            SelectObject(dc, old);
            ReleaseDC(control, dc);
        }
        (r.right, r.bottom)
    }
}

/// Fills a page from the top and from the bottom.
struct Placer<'a> {
    ui: &'a Ui,
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
    placed: HashMap<i32, RECT>,
    frames: Vec<Frame>,
}

impl Placer<'_> {
    fn put(&mut self, id: i32, left: i32, top: i32, width: i32, height: i32) {
        self.placed.insert(id, RECT { left, top, right: left + width, bottom: top + height });
    }

    fn frame(&mut self, id: i32, kind: Kind, left: i32, top: i32, width: i32, height: i32) {
        let at = RECT { left, top, right: left + width, bottom: top + height };
        self.frames.push(Frame { id, kind, at });
    }

    /// A text box in its frame. With a scroll bar it goes up to the right edge.
    fn boxed(&mut self, id: i32, kind: Kind, left: i32, top: i32, width: i32, height: i32) {
        self.frame(id, kind, left, top, width, height);
        let px = |n| self.ui.px(n);
        let (above, right) = if is_long_text(id) {
            (px(6), px(EDGE))
        } else {
            ((height - self.ui.line_height(self.ui.control(id))) / 2, px(INSET))
        };
        self.put(id, left + px(INSET), top + above, width - px(INSET) - right, height - 2 * above);
    }

    fn width(&self) -> i32 {
        self.right - self.left
    }

    fn whole(&mut self, id: i32, height: i32) {
        self.put(id, self.left, self.top, self.width(), height);
        self.top += height + self.ui.px(GAP);
    }

    /// Texts that may be several lines long, or empty.
    fn notes(&mut self, ids: &[i32]) {
        for &id in ids {
            if self.ui.length(id) > 0 {
                let height = self.ui.measure(id, self.width()).1;
                self.whole(id, height);
            }
        }
    }

    fn notes_below(&mut self, ids: &[i32]) {
        for &id in ids.iter().rev() {
            if self.ui.length(id) > 0 {
                let height = self.ui.measure(id, self.width()).1;
                self.bottom -= height;
                self.put(id, self.left, self.bottom, self.width(), height);
                self.bottom -= self.ui.px(GAP);
            }
        }
    }

    fn label(&mut self, id: i32) {
        let height = self.ui.measure(id, self.width()).1;
        self.put(id, self.left, self.top, self.width(), height);
        self.top += height + self.ui.px(4);
    }

    fn choices_width(&self, ids: &[i32]) -> i32 {
        let widths = ids.iter().map(|&id| self.ui.measure(id, 9999).0 + self.ui.button_extra(id));
        widths.sum::<i32>() + 2 * self.ui.px(EDGE)
    }

    /// Side by side from `left` in one frame, as wide as their texts.
    fn choices(&mut self, left: i32, ids: &[i32]) {
        let (edge, height) = (self.ui.px(EDGE), self.ui.px(LINE));
        self.frame(ids[0], Kind::Choices, left, self.top, self.choices_width(ids), height);
        let mut left = left + edge;
        for &id in ids {
            let width = self.ui.measure(id, 9999).0 + self.ui.button_extra(id);
            self.put(id, left, self.top + edge, width, height - 2 * edge);
            left += width;
        }
        self.top += height + self.ui.px(GAP);
    }

    fn button_width(&self, id: i32) -> i32 {
        self.ui.measure(id, 9999).0 + self.ui.button_extra(id)
    }

    fn buttons_below(&mut self, ids: &[i32]) {
        let height = self.ui.px(BUTTON);
        let mut left = self.left;
        self.bottom -= height;
        for &id in ids {
            let width = self.button_width(id);
            self.put(id, left, self.bottom, width, height);
            left += width + self.ui.px(GAP);
        }
        self.bottom -= self.ui.px(GAP) + self.ui.px(2);
    }

    /// Two texts side by side in what is left, each below its label.
    fn columns(&mut self, columns: [(i32, i32); 2]) {
        let gap = self.ui.px(GAP + 4);
        let width = (self.width() - gap) / 2;
        let label = columns.iter().map(|c| self.ui.measure(c.0, width).1).max().unwrap_or(0);
        let places = [(self.left, Kind::Input), (self.left + width + gap, Kind::Card)];
        for ((left, kind), (name, text)) in places.into_iter().zip(columns) {
            self.put(name, left, self.top, width, label);
            let top = self.top + label + self.ui.px(4);
            self.boxed(text, kind, left, top, width, self.bottom - top);
        }
    }

    /// Each in a card: its name, the result, and a button to copy it.
    fn results(&mut self, first: i32, lines: [i32; 4]) {
        let (inset, edge) = (self.ui.px(INSET), self.ui.px(EDGE));
        let (names, line, button) = (self.ui.px(NAMES), self.ui.px(LINE), self.ui.px(LINE) - 2 * edge);
        let text = self.ui.line_height(self.ui.control(first + 1));
        for (at, lines) in (first..).step_by(3).zip(lines) {
            let height = line + (lines - 1) * text;
            self.frame(at + 1, Kind::Card, self.left, self.top, self.width(), height);
            let name = self.ui.measure(at, names).1;
            self.put(at, self.left + inset, self.top + (line - name) / 2, names - inset, name);
            let left = self.left + names;
            let right = self.right - edge - button;
            self.put(at + 1, left, self.top + (line - text) / 2, right - self.ui.px(4) - left, lines * text);
            self.put(at + 2, right, self.top + edge, button, button);
            self.top += height + self.ui.px(4);
        }
        self.top += self.ui.px(4);
    }

    fn bijoy(&mut self) {
        self.choices(self.left, &[id::TO_UNICODE, id::TO_BIJOY]);
        if self.ui.is_checked(id::TO_BIJOY) {
            self.choices(self.left, &[id::NEWER, id::OLDER]);
            self.notes(&[id::FONTS_NOTE]);
        }
        self.buttons_below(&[id::BIJOY_COPY, id::BIJOY_SWAP, id::BIJOY_CLEAR]);
        self.notes_below(&[id::BIJOY_NOTE, id::BIJOY_SAID]);
        self.columns([(id::BIJOY_LABEL, id::BIJOY_IN), (id::BIJOY_OUT_LABEL, id::BIJOY_OUT)]);
    }

    fn banglish(&mut self) {
        self.buttons_below(&[id::BANGLISH_COPY, id::BANGLISH_CLEAR]);
        self.notes_below(&[id::BANGLISH_NOTE, id::BANGLISH_SAID]);
        self.columns([(id::BANGLISH_LABEL, id::BANGLISH_IN), (id::BANGLISH_OUT_LABEL, id::BANGLISH_OUT)]);
    }

    fn fix(&mut self) {
        self.buttons_below(&[id::FIX_APPLY, id::FIX_COPY, id::FIX_CLEAR]);
        self.notes_below(&[id::FIX_SAID]);
        self.label(id::FIX_LABEL);
        let height = (self.bottom - self.top) * 45 / 100;
        self.boxed(id::FIX_TEXT, Kind::Input, self.left, self.top, self.width(), height);
        self.top += height + self.ui.px(GAP);
        self.notes(&[id::FIX_NOTE]);
        let (height, edge) = (self.bottom - self.top, self.ui.px(EDGE));
        self.frame(id::FIX_LIST, Kind::Card, self.left, self.top, self.width(), height);
        self.put(id::FIX_LIST, self.left + edge, self.top + edge, self.width() - 2 * edge, height - 2 * edge);
    }

    fn numbers(&mut self) {
        let (names, line, inset) = (self.ui.px(NAMES), self.ui.px(LINE), self.ui.px(INSET));
        let name = self.ui.measure(id::NUMBER_LABEL, names).1;
        self.put(id::NUMBER_LABEL, self.left + inset, self.top + (line - name) / 2, names - 2 * inset, name);
        let (row, choices) = (self.top, [id::LOKKHO, id::LAKH]);
        let choices_left = self.right - self.choices_width(&choices);
        let left = self.left + names - inset;
        self.boxed(id::NUMBER, Kind::Input, left, row, choices_left - self.ui.px(GAP) - left, line);
        self.choices(choices_left, &choices);
        self.top = row + line + self.ui.px(4);
        let indent = names + self.ui.px(4);
        self.left += indent;
        self.notes(&[id::NUMBER_NOTE]);
        self.left -= indent;
        self.results(id::NUMBER_RESULTS, [1, 1, 2, 2]);
        // There is no room for both in a small window.
        self.notes(&[if self.ui.length(id::NUMBERS_SAID) > 0 { id::NUMBERS_SAID } else { id::CHEQUE_NOTE }]);
        self.buttons_below(&[id::DIGITS_BANGLA, id::DIGITS_ENGLISH, id::DIGITS_COPY]);
        self.label(id::DIGITS_LABEL);
        self.boxed(id::DIGITS, Kind::Input, self.left, self.top, self.width(), self.bottom - self.top);
    }

    fn date(&mut self) {
        let (names, inset) = (self.ui.px(NAMES), self.ui.px(INSET));
        let height = self.ui.px(BUTTON);
        let name = self.ui.measure(id::DATE_LABEL, names).1;
        self.put(id::DATE_LABEL, self.left + inset, self.top + (height - name) / 2, names - 2 * inset, name);
        let (left, width) = (self.left + names - inset, self.ui.px(170));
        self.put(id::DATE, left, self.top, width, height);
        let today = self.button_width(id::TODAY);
        self.put(id::TODAY, left + width + self.ui.px(GAP), self.top, today, height);
        self.top += height + self.ui.px(GAP + 4);
        let both = if self.ui.is_narrow() { 2 } else { 1 };
        self.results(id::DATE_RESULTS, [1, 1, 1, both]);
        self.notes(&[id::DATE_NOTE, id::CALENDAR_NOTE, id::DATE_SAID]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_are_whole() {
        let text: Vec<u16> = "কোটি  টাকা\r\nab".encode_utf16().collect();
        let left = |asked| move |at| (at, asked);
        let go = |(at, asked)| word_edge(&text, at, WB_LEFT, asked);
        assert_eq!([0, 2, 5, 6, 8, 10, 12, 13, 99].map(left(false)).map(go), [0, 0, 0, 0, 6, 6, 10, 12, 12]);
        assert_eq!([0, 2, 5, 6, 8, 10, 12, 13].map(left(true)).map(go), [0, 0, 0, 6, 6, 10, 12, 12]);
        let right = |at| word_edge(&text, at, WB_RIGHT, false);
        assert_eq!([0, 1, 4, 6, 7, 10, 11, 13].map(right), [0, 6, 6, 6, 10, 10, 12, 14]);
        let long = vec![0x61; 1000];
        assert_eq!([WB_LEFT, WB_RIGHT].map(|code| word_edge(&long, 500, code, false)), [300, 700]);
    }
}
