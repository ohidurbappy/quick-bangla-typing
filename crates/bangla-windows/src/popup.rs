//! The window beside the caret: candidates, next words, or the current mode.
//! It never takes the focus.

use crate::composer::View;
use crate::draw::{Layout, Panel, Style};
use crate::focus::{self, Focus, Spot};
use crate::hook::POPUP;
use crate::theme::{colorref, set_attribute, Theme};
use crate::{to_app, PICKED, SETTLED};
use std::cell::RefCell;
use std::ptr::null_mut;
use std::sync::atomic::Ordering;
use std::time::Instant;
use windows_sys::core::w;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{DWMWA_BORDER_COLOR, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const SETTLE: usize = 1;
const EXPIRE: usize = 2;
/// Long enough for an app to draw the text just sent and move its caret.
const SETTLE_MS: u32 = 70;
const PREDICTIONS_MS: u32 = 5000;
const MODE_MS: u32 = 900;
/// `WM_MOUSELEAVE`, which windows-sys keeps with the common controls.
const MOUSE_LEFT: u32 = 0x02A3;

struct Popup {
    window: HWND,
    /// Windows 11 rounds the corners and draws the border itself.
    framed_by_dwm: bool,
    theme: Theme,
    style: Style,
    panel: Panel,
    /// When the word on it was begun, which tells it from the next.
    word: Option<Instant>,
    version: u32,
    layout: Layout,
    hover: Option<usize>,
    /// Which side of the line the popup is on, for as long as it is shown.
    side: Option<Side>,
    /// The first letter of the word, as far as the caret has shown it.
    start: Option<RECT>,
}

thread_local! {
    static STATE: RefCell<Option<Popup>> = const { RefCell::new(None) };
}

fn with<R>(f: impl FnOnce(&mut Popup) -> R) -> Option<R> {
    STATE.with(|s| s.try_borrow_mut().ok()?.as_mut().map(f))
}

pub fn create() {
    let class = w!("BanglaKeyboardPopup");
    let window = unsafe {
        let instance = GetModuleHandleW(std::ptr::null());
        let info = WNDCLASSW {
            style: CS_DROPSHADOW,
            lpfnWndProc: Some(on_message),
            hInstance: instance,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            lpszClassName: class,
            ..Default::default()
        };
        RegisterClassW(&info);
        let style = WS_EX_NOACTIVATE | WS_EX_TOPMOST | WS_EX_TOOLWINDOW;
        CreateWindowExW(
            style,
            class,
            w!("Bangla Keyboard"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            instance,
            std::ptr::null(),
        )
    };
    POPUP.store(window as isize, Ordering::Relaxed);
    let framed_by_dwm = set_attribute(window, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND as u32);
    STATE.set(Some(Popup {
        window,
        framed_by_dwm,
        theme: Theme::now(),
        style: Style::new(96),
        panel: Panel::View(View::Hidden),
        word: None,
        version: 0,
        layout: Layout::default(),
        hover: None,
        side: None,
        start: None,
    }));
}

/// Between the text and the popup.
const GAP: i32 = 5;
/// The popup starts this far left of the caret, so that the words in it are
/// below the one in the text.
const INDENT: i32 = 16;
/// Text boxes taller than this have several lines.
const ONE_LINE: i32 = 64;
/// A search box this far down is still at the top of its window.
const AT_THE_TOP: i32 = 80;

/// Where the text is, and the part of the screen the popup may use.
#[derive(Clone, Copy)]
pub struct Place {
    line: RECT,
    /// The caret is not known; `line` is the bottom of the window.
    guessed: bool,
    /// A window that would cover the popup, like the Start menu: stay off it.
    cover: Option<RECT>,
    work: RECT,
    dpi: i32,
}

/// Which way to go from the line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    Below,
    Above,
    /// Right above the window that would cover the popup.
    OverCover,
    BesideCover,
}

impl Place {
    /// May wait for the other program.
    pub fn find() -> Option<Place> {
        let focus = Focus::current();
        let mut window = RECT::default();
        if unsafe { GetWindowRect(focus.window, &mut window) } == 0 {
            return None;
        }
        let cover = focus::is_above_all(focus.window).then_some(window);
        let spot = focus::spot(&focus);
        let (Spot::Caret(around) | Spot::Field(around)) = spot.unwrap_or(Spot::Field(window));
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let (mut dpi, mut unused) = (96, 0);
        unsafe {
            // A maximized window reaches a little into the monitors around it.
            let middle = POINT { x: (around.left + around.right) / 2, y: (around.top + around.bottom) / 2 };
            let monitor = MonitorFromPoint(middle, MONITOR_DEFAULTTONEAREST);
            GetMonitorInfoW(monitor, &mut info);
            GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut unused);
        }
        let mut place = Place { line: around, guessed: false, cover, work: info.rcWork, dpi: dpi as i32 };
        if !matches!(spot, Some(Spot::Caret(_))) {
            place.near(around);
        }
        Some(place)
    }

    /// The caret is somewhere in `field`.
    fn near(&mut self, field: RECT) {
        self.guessed = field.bottom - field.top > self.px(ONE_LINE);
        self.line = if self.guessed {
            let middle = (field.left + field.right) / 2;
            RECT { left: middle, top: field.bottom - 1, right: middle, bottom: field.bottom }
        } else {
            RECT { left: field.left + self.px(INDENT), ..field }
        };
    }

    fn px(&self, n: i32) -> i32 {
        (n * self.dpi + 48) / 96
    }

    /// Whether a popup of this height fits between the top of the screen and a
    /// window that has its text box at the top. Such windows leave some space
    /// around what they show, so the popup needs none.
    fn fits_over_cover(&self, height: i32) -> bool {
        self.cover.is_some_and(|c| {
            !self.guessed && self.line.top - c.top < self.px(AT_THE_TOP) && c.top - height >= self.work.top
        })
    }

    /// A row of candidates fits over many a Start menu that leaves no room for a
    /// list.
    fn wants_strip(&self, list: i32, strip: i32) -> bool {
        !self.fits_over_cover(list) && self.fits_over_cover(strip)
    }

    /// Below the line if `height` fits there or fits nowhere.
    fn side(&self, height: i32) -> Side {
        let gap = self.px(GAP);
        let fits_below = self.line.bottom + gap + height <= self.work.bottom;
        let fits_above = self.line.top - gap - height >= self.work.top;
        match self.cover {
            Some(_) if self.fits_over_cover(height) => Side::OverCover,
            Some(_) => Side::BesideCover,
            None if self.guessed || (!fits_below && fits_above) => Side::Above,
            None => Side::Below,
        }
    }

    fn position(&self, size: SIZE, side: Side) -> POINT {
        let gap = self.px(GAP);
        let cover = self.cover.unwrap_or(self.line);
        let x = match side {
            Side::BesideCover => {
                let (left, right) = (cover.left - gap - size.cx, cover.right + gap);
                let right_fits = right + size.cx <= self.work.right;
                // Some cover the screen and are mostly transparent: try its edge.
                if !right_fits && left >= self.work.left {
                    left
                } else {
                    right
                }
            }
            _ if self.guessed => self.line.left - size.cx / 2,
            _ => self.line.left - self.px(INDENT),
        };
        let y = match side {
            Side::Below => self.line.bottom + gap,
            Side::Above => self.line.top - gap - size.cy,
            Side::OverCover => cover.top - size.cy,
            Side::BesideCover => self.line.top,
        };
        POINT {
            x: x.min(self.work.right - size.cx).max(self.work.left),
            y: y.min(self.work.bottom - size.cy).max(self.work.top),
        }
    }
}

/// `word` is when the word in the panel was begun, if there is one.
pub fn show(panel: Panel, word: Option<Instant>, version: u32, place: &Place) {
    let shown = with(|p| {
        // In a burst of keys the end of a word may never have been shown, so
        // letters alone do not tell whether this is still the same one.
        let continues = word.is_some() && word == p.word;
        p.word = word;
        if !continues {
            p.side = None;
            p.start = None;
            p.hover = None;
            p.theme = Theme::now();
            if p.framed_by_dwm {
                set_attribute(p.window, DWMWA_BORDER_COLOR, colorref(p.theme.popup_border));
            }
        }
        if p.style.dpi != place.dpi {
            p.style = Style::new(place.dpi);
            p.layout = Layout::default();
        }
        if !continues {
            p.layout = Layout::default();
        }
        let life = match panel {
            Panel::View(View::Next(_)) => Some(PREDICTIONS_MS),
            Panel::Mode { .. } => Some(MODE_MS),
            _ => None,
        };
        p.panel = panel;
        p.version = version;
        p.lay_out(place);
        unsafe {
            KillTimer(p.window, EXPIRE);
            if let Some(ms) = life {
                SetTimer(p.window, EXPIRE, ms, None);
            }
            SetTimer(p.window, SETTLE, SETTLE_MS, None);
        }
    });
    if shown.is_some() {
        put(place);
    }
}

/// Nothing is being typed. What says the mode stays for its time: the switch
/// itself ends the word.
pub fn hide_words() {
    if with(|p| matches!(p.panel, Panel::Mode { .. })) != Some(true) {
        hide();
    }
}

pub fn hide() {
    let window = with(|p| {
        p.panel = Panel::View(View::Hidden);
        p.word = None;
        unsafe {
            KillTimer(p.window, SETTLE);
            KillTimer(p.window, EXPIRE);
        }
        p.window
    });
    if let Some(window) = window {
        unsafe { ShowWindow(window, SW_HIDE) };
    }
}

/// Follow the caret, which may have moved since `show`.
pub fn settle() {
    let visible = || with(|p| unsafe { IsWindowVisible(p.window) } != 0) == Some(true);
    if visible() {
        if let Some(place) = Place::find().filter(|_| visible()) {
            put(&place);
        }
    }
}

/// Where the word starts, so that the popup stays put while the caret moves on.
/// `start` is the leftmost caret so far, unless `caret` is on another line.
fn start_of_word(start: Option<RECT>, caret: RECT) -> RECT {
    match start {
        Some(s) if (s.top - caret.top).abs() * 2 < caret.bottom - caret.top => {
            RECT { left: s.left.min(caret.left), ..caret }
        }
        _ => caret,
    }
}

impl Popup {
    /// Arrange the panel for the room there is at `place`.
    fn lay_out(&mut self, place: &Place) {
        self.layout = match &self.panel {
            Panel::View(View::Word { items, .. })
                if place.wants_strip(self.style.full_height(), self.style.strip_height()) =>
            {
                self.style.strip(items, place.work.right - place.work.left)
            }
            panel => {
                let at_least = if self.layout.strip { SIZE::default() } else { self.layout.size };
                self.style.layout(panel, at_least)
            }
        };
    }
}

/// Move the popup to the text. The window is touched outside `with`, since it
/// answers with messages that need the state.
fn put(place: &Place) {
    let Some((window, at, size)) = with(|p| {
        let mut place = *place;
        let mut room = p.layout.size.cy;
        if matches!(p.panel, Panel::View(View::Word { .. })) {
            // The Start menu may have made way for Search in the meantime.
            p.lay_out(&place);
            room = if p.layout.strip { p.layout.size.cy } else { p.style.full_height() };
            if !place.guessed {
                place.line = start_of_word(p.start, place.line);
                p.start = Some(place.line);
            }
        }
        // Stay on one side of the line, but not of a window that comes and goes.
        let side = p.side.filter(|_| place.cover.is_none()).unwrap_or_else(|| place.side(room));
        if !place.guessed && place.cover.is_none() {
            p.side = Some(side);
        }
        (p.window, place.position(p.layout.size, side), p.layout.size)
    }) else {
        return;
    };
    unsafe {
        SetWindowPos(window, HWND_TOPMOST, at.x, at.y, size.cx, size.cy, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        InvalidateRect(window, null_mut(), 0);
        UpdateWindow(window);
    }
}

fn paint(window: HWND) {
    let mut ps = PAINTSTRUCT::default();
    unsafe {
        let dc = BeginPaint(window, &mut ps);
        with(|p| {
            let canvas = p.style.paint(&p.panel, &p.layout, &p.theme, !p.framed_by_dwm, p.hover);
            canvas.show(dc);
        });
        EndPaint(window, &ps);
    }
}

fn cell_at(lparam: LPARAM) -> Option<usize> {
    let at = POINT { x: lparam as i16 as i32, y: (lparam >> 16) as i16 as i32 };
    with(|p| p.layout.cells.iter().position(|c| unsafe { PtInRect(c, at) } != 0)).flatten()
}

fn set_hover(window: HWND, cell: Option<usize>) {
    if with(|p| std::mem::replace(&mut p.hover, cell) != cell) == Some(true) {
        unsafe { InvalidateRect(window, null_mut(), 0) };
    }
}

unsafe extern "system" fn on_message(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        WM_MOUSEACTIVATE => return MA_NOACTIVATE as LRESULT,
        WM_PAINT => paint(window),
        WM_ERASEBKGND => return 1,
        WM_TIMER if wparam == SETTLE => {
            KillTimer(window, SETTLE);
            to_app(SETTLED, 0, 0);
        }
        WM_TIMER => hide(),
        WM_MOUSEMOVE => {
            set_hover(window, cell_at(lparam));
            let mut track = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: window,
                dwHoverTime: 0,
            };
            TrackMouseEvent(&mut track);
        }
        MOUSE_LEFT => set_hover(window, None),
        WM_LBUTTONUP => {
            if let (Some(cell), Some(version)) = (cell_at(lparam), with(|p| p.version)) {
                to_app(PICKED, version as usize, cell as isize);
            }
        }
        _ => return DefWindowProcW(window, message, wparam, lparam),
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The popup for two seconds, wherever the caret is now, to be looked at:
    /// `cargo test -p bangla-windows shown_where_you_type -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn shown_where_you_type() {
        use crate::composer::Item;
        use std::time::{Duration, Instant};
        use windows_sys::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
        unsafe { CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32) };
        create();
        let words = ["আমার", "আমর", "আমরা", "আমাদের", "আমারই", "আমারও", "অমর"];
        let items = words.map(|w| Item { text: w.into(), completion: false }).to_vec();
        let start = Instant::now();
        let place = Place::find().expect("nothing has the focus");
        println!("found in {:?}, caret known: {}", start.elapsed(), !place.guessed);
        show(Panel::View(View::Word { roman: "amar".into(), items, selected: 0 }), Some(start), 1, &place);
        settle();
        let mut msg = MSG::default();
        while start.elapsed() < Duration::from_secs(2) {
            while unsafe { PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) } != 0 {
                unsafe { DispatchMessageW(&msg) };
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        with(|p| {
            let mut r = RECT::default();
            unsafe { GetWindowRect(p.window, &mut r) };
            println!("{:?} at {},{} to {},{}", p.side, r.left, r.top, r.right, r.bottom);
        });
    }

    const SIZE_: SIZE = SIZE { cx: 200, cy: 270 };

    fn place(x: i32, y: i32) -> Place {
        let work = RECT { left: 0, top: 0, right: 1920, bottom: 1040 };
        Place {
            line: RECT { left: x, top: y, right: x + 1, bottom: y + 20 },
            guessed: false,
            cover: None,
            work,
            dpi: 96,
        }
    }

    fn put(p: &Place) -> (i32, i32) {
        let at = p.position(SIZE_, p.side(SIZE_.cy));
        (at.x, at.y)
    }

    #[test]
    fn stays_on_screen_and_off_the_line() {
        assert_eq!(put(&place(500, 100)), (484, 125));
        assert_eq!(put(&place(500, 1000)), (484, 725));
        assert_eq!(put(&place(1910, 100)), (1720, 125));
        assert_eq!(put(&place(2, 100)), (0, 125));
        // Nowhere to go: on screen matters more.
        let mut small = place(500, 100);
        small.work.bottom = 300;
        assert_eq!(put(&small), (484, 30));
    }

    #[test]
    fn stays_beside_what_would_cover_it() {
        let beside = |left, right| {
            let mut p = place(45, 76);
            p.cover = Some(RECT { left, top: 47, right, bottom: 797 });
            assert!(!p.wants_strip(SIZE_.cy, 48));
            put(&p)
        };
        // Start on the left, in the middle, on the right, and over everything.
        assert_eq!(beside(0, 800), (805, 76));
        assert_eq!(beside(560, 1360), (1365, 76));
        assert_eq!(beside(1100, 1900), (895, 76));
        assert_eq!(beside(0, 1920), (1720, 76));
    }

    #[test]
    fn sits_on_a_start_menu_with_room_above() {
        let start = |top| {
            let mut p = place(89, top + 35);
            p.cover = Some(RECT { left: 0, top, right: 800, bottom: top + 750 });
            p
        };
        // Above it, and over the caret.
        assert_eq!(put(&start(290)), (73, 20));
        assert!(!start(290).wants_strip(270, 42));
        // Too little for a list, enough for a row.
        let low = start(47);
        assert!(low.wants_strip(270, 42));
        let at = low.position(SIZE { cx: 500, cy: 42 }, low.side(42));
        assert_eq!((at.x, at.y), (73, 5));
        // The box is at the bottom, or nobody knows where.
        let mut bottom = start(290);
        bottom.line.top = 900;
        assert_eq!(bottom.side(42), Side::BesideCover);
        let mut unknown = start(290);
        unknown.guessed = true;
        assert_eq!(unknown.side(42), Side::BesideCover);
    }

    #[test]
    fn without_a_caret_the_text_box_will_do() {
        let mut p = place(0, 0);
        p.near(RECT { left: 300, top: 200, right: 700, bottom: 232 });
        assert_eq!(put(&p), (300, 237));
        p.near(RECT { left: 300, top: 200, right: 700, bottom: 900 });
        assert_eq!(put(&p), (400, 624));
    }

    #[test]
    fn the_mode_outlasts_the_end_of_a_word() {
        create();
        let panel_after = |panel| {
            with(|p| p.panel = panel);
            hide_words();
            with(|p| matches!(p.panel, Panel::View(View::Hidden)))
        };
        assert_eq!(panel_after(Panel::Mode { bangla: true }), Some(false));
        assert_eq!(panel_after(Panel::View(View::Next(Vec::new()))), Some(true));
    }

    #[test]
    fn stays_put_while_the_caret_moves_on() {
        let caret = |x, y| place(x, y).line;
        let at = |start: Option<RECT>, x, y| start_of_word(start, caret(x, y));
        let first = at(None, 508, 100);
        assert_eq!(at(Some(first), 530, 100).left, 508);
        // The first caret was seen too late, or the word is on the next line now.
        assert_eq!(at(Some(first), 500, 101).left, 500);
        assert_eq!(at(Some(first), 20, 122).left, 20);
        assert_eq!(at(Some(first), 520, 122).left, 520);
    }

    #[test]
    fn unknown_caret_means_the_bottom_of_the_window() {
        let mut p = place(960, 800);
        p.guessed = true;
        assert_eq!(put(&p), (860, 525));
    }
}
