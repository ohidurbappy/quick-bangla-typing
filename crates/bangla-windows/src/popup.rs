//! The window beside the caret: candidates, next words, or the current mode.
//! It never takes the focus.

use crate::composer::View;
use crate::draw::{Layout, Panel, Style, Theme, DARK, LIGHT};
use crate::focus::{self, Focus};
use crate::hook::POPUP;
use crate::{to_app, PICKED, SETTLED};
use std::cell::RefCell;
use std::ptr::null_mut;
use std::sync::atomic::Ordering;
use windows_sys::core::w;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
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
    theme: &'static Theme,
    style: Style,
    panel: Panel,
    version: u32,
    layout: Layout,
    hover: Option<usize>,
    /// Which side of the line the popup is on, for as long as it is shown.
    above: Option<bool>,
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
        theme: &LIGHT,
        style: Style::new(96),
        panel: Panel::View(View::Hidden),
        version: 0,
        layout: Layout::default(),
        hover: None,
        above: None,
    }));
}

fn set_attribute(window: HWND, attribute: i32, value: u32) -> bool {
    unsafe { DwmSetWindowAttribute(window, attribute as u32, (&raw const value).cast(), 4) >= 0 }
}

fn apps_are_light() -> bool {
    let (mut light, mut size) = (1u32, 4u32);
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            null_mut(),
            (&raw mut light).cast(),
            &mut size,
        );
    }
    light != 0
}

/// Where the text is, and the part of the screen the popup may use.
pub struct Place {
    line: RECT,
    /// The caret is not known; `line` is the bottom of the window.
    guessed: bool,
    work: RECT,
    dpi: i32,
}

impl Place {
    /// May wait for the other program.
    pub fn find() -> Option<Place> {
        let focus = Focus::current();
        let caret = focus::caret(&focus);
        let line = match caret {
            Some(r) => r,
            None => {
                let mut r = RECT::default();
                if unsafe { GetWindowRect(focus.window, &mut r) } == 0 {
                    return None;
                }
                let middle = (r.left + r.right) / 2;
                RECT { left: middle, top: r.bottom - 1, right: middle, bottom: r.bottom }
            }
        };
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let (mut dpi, mut unused) = (96, 0);
        unsafe {
            let monitor = MonitorFromPoint(POINT { x: line.left, y: line.top }, MONITOR_DEFAULTTONEAREST);
            GetMonitorInfoW(monitor, &mut info);
            GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut unused);
        }
        Some(Place { line, guessed: caret.is_none(), work: info.rcWork, dpi: dpi as i32 })
    }

    /// Below the line if `height` fits there or fits nowhere.
    fn above(&self, height: i32, gap: i32) -> bool {
        let fits_below = self.line.bottom + gap + height <= self.work.bottom;
        let fits_above = self.line.top - gap - height >= self.work.top;
        self.guessed || (!fits_below && fits_above)
    }

    fn position(&self, size: SIZE, above: bool, gap: i32, indent: i32) -> POINT {
        let x = if self.guessed { self.line.left - size.cx / 2 } else { self.line.left - indent };
        let y = if above { self.line.top - gap - size.cy } else { self.line.bottom + gap };
        POINT {
            x: x.min(self.work.right - size.cx).max(self.work.left),
            y: y.min(self.work.bottom - size.cy).max(self.work.top),
        }
    }
}

pub fn show(panel: Panel, version: u32, place: &Place) {
    let shown = with(|p| {
        let continues = matches!((&p.panel, &panel), (Panel::View(View::Word { .. }), Panel::View(View::Word { .. })));
        if !continues {
            p.above = None;
            p.hover = None;
            p.theme = if apps_are_light() { &LIGHT } else { &DARK };
            if p.framed_by_dwm {
                let [_, r, g, b] = p.theme.border.to_be_bytes();
                set_attribute(p.window, DWMWA_BORDER_COLOR, u32::from_be_bytes([0, b, g, r]));
            }
        }
        if p.style.dpi != place.dpi {
            p.style = Style::new(place.dpi);
            p.layout = Layout::default();
        }
        let at_least = if continues { p.layout.size } else { SIZE::default() };
        p.layout = p.style.layout(&panel, at_least);
        let life = match panel {
            Panel::View(View::Next(_)) => Some(PREDICTIONS_MS),
            Panel::Mode { .. } => Some(MODE_MS),
            _ => None,
        };
        p.panel = panel;
        p.version = version;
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

pub fn hide() {
    let window = with(|p| {
        p.panel = Panel::View(View::Hidden);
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

/// Move the popup to the text. The window is touched outside `with`, since it
/// answers with messages that need the state.
fn put(place: &Place) {
    let Some((window, at, size)) = with(|p| {
        let gap = p.style.px(5);
        let room = match p.panel {
            Panel::View(View::Word { .. }) => p.style.full_height(),
            _ => p.layout.size.cy,
        };
        let above = *p.above.get_or_insert_with(|| place.above(room, gap));
        (p.window, place.position(p.layout.size, above, gap, p.style.px(16)), p.layout.size)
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
            let canvas = p.style.paint(&p.panel, &p.layout, p.theme, !p.framed_by_dwm, p.hover);
            BitBlt(dc, 0, 0, p.layout.size.cx, p.layout.size.cy, canvas.dc, 0, 0, SRCCOPY);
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

    const SIZE_: SIZE = SIZE { cx: 200, cy: 270 };

    fn place(x: i32, y: i32) -> Place {
        let work = RECT { left: 0, top: 0, right: 1920, bottom: 1040 };
        Place { line: RECT { left: x, top: y, right: x + 1, bottom: y + 20 }, guessed: false, work, dpi: 96 }
    }

    fn put(p: &Place) -> (i32, i32) {
        let at = p.position(SIZE_, p.above(SIZE_.cy, 5), 5, 16);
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
    fn unknown_caret_means_the_bottom_of_the_window() {
        let mut p = place(960, 800);
        p.guessed = true;
        assert_eq!(put(&p), (860, 525));
    }
}
