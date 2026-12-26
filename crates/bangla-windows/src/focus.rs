//! Where typing goes: the focused control, whether it is a password field, and
//! where its caret is on the screen.

use crate::com::Object;
use crate::uia::Element;
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::OnceLock;
use windows_sys::core::{s, w, BOOL, BSTR, GUID, HRESULT};
use windows_sys::Win32::Foundation::{SysFreeString, HWND, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::ClientToScreen;
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows_sys::Win32::System::Threading::GetCurrentProcessId;
use windows_sys::Win32::System::Variant::{VARIANT, VT_DISPATCH, VT_I4};
use windows_sys::Win32::UI::Accessibility::AccessibleObjectFromWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Focus {
    pub window: HWND,
    pub control: HWND,
    pub thread: u32,
    process: u32,
}

impl Default for Focus {
    fn default() -> Self {
        Focus { window: null_mut(), control: null_mut(), thread: 0, process: 0 }
    }
}

impl Focus {
    pub fn current() -> Focus {
        let window = unsafe { GetForegroundWindow() };
        if window.is_null() {
            return Focus::default();
        }
        let mut process = 0;
        let thread = unsafe { GetWindowThreadProcessId(window, &mut process) };
        let control = match gui_info(thread) {
            Some(info) if !info.hwndFocus.is_null() => info.hwndFocus,
            _ => window,
        };
        Focus { window, control, thread, process }
    }

    pub fn is_ours(&self) -> bool {
        self.process == unsafe { GetCurrentProcessId() }
    }
}

fn gui_info(thread: u32) -> Option<GUITHREADINFO> {
    let mut info = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
    (unsafe { GetGUIThreadInfo(thread, &mut info) } != 0).then_some(info)
}

/// Whether Windows draws this window over every ordinary one, topmost or not:
/// the Start menu, Search and the like. Only undocumented functions tell, or let
/// a program do the same, and those want a signature and an installation.
pub fn is_above_all(window: HWND) -> bool {
    type F = unsafe extern "system" fn(HWND, *mut u32) -> BOOL;
    static GET_WINDOW_BAND: OnceLock<Option<F>> = OnceLock::new();
    const DESKTOP: u32 = 1;
    let get = GET_WINDOW_BAND.get_or_init(|| unsafe {
        let f = GetProcAddress(GetModuleHandleW(w!("user32.dll")), s!("GetWindowBand"))?;
        Some(std::mem::transmute::<unsafe extern "system" fn() -> isize, F>(f))
    });
    let mut band = 0;
    get.is_some_and(|get| unsafe { get(window, &mut band) } != 0 && band > DESKTOP)
}

/// The quick check, for classic edit controls.
pub fn is_password_box(control: HWND) -> bool {
    let style = unsafe { GetWindowLongW(control, GWL_STYLE) };
    // The bit means something else to controls that are not text boxes.
    style & ES_PASSWORD != 0 && class(control).contains("edit")
}

/// Lists of files, mails and the like. Letters look something up there, and
/// Backspace does something else entirely: Explorer goes back a folder. A name
/// being edited is in a text box of its own.
pub fn is_list(control: HWND) -> bool {
    const LISTS: [&str; 5] = ["directuihwnd", "syslistview32", "systreeview32", "listbox", "outlookgrid"];
    LISTS.contains(&class(control).as_str())
}

/// The name of the window class, in lower case.
fn class(control: HWND) -> String {
    let mut name = [0u16; 64];
    let n = unsafe { GetClassNameW(control, name.as_mut_ptr(), name.len() as i32) };
    String::from_utf16_lossy(&name[..n as usize]).to_ascii_lowercase()
}

/// The slow check, for browsers and everything else that draws its own fields.
/// It waits for the other program, so never call it from a hook. `None` means
/// ask again: a browser describes its pages only once somebody has shown an
/// interest, and says the page is busy until then.
pub fn is_password_field(control: HWND) -> Option<bool> {
    if unsafe { IsHungAppWindow(control) } != 0 {
        return None;
    }
    let Some((object, id)) = Accessible::field(control) else { return Some(false) };
    let state = object.state(id);
    if id == 0 && state & STATE_SYSTEM_BUSY != 0 {
        object.show_interest();
        return None;
    }
    Some(state & STATE_SYSTEM_PROTECTED != 0)
}

/// Where typing goes, in screen coordinates.
#[derive(Clone, Copy)]
pub enum Spot {
    Caret(RECT),
    /// Nobody tells where the caret is, but this has the focus: a text box, or
    /// everything the window shows.
    Field(RECT),
}

/// Ask every interface that may know, the quickest first. Waits for the other
/// program.
pub fn spot(focus: &Focus) -> Option<Spot> {
    if unsafe { IsHungAppWindow(focus.control) } != 0 {
        return None;
    }
    let windows = [focus.window, focus.control].map(outline);
    // Some programs answer with a caret they do not use, or used elsewhere.
    let caret = |r: &RECT| r.bottom - r.top > 3 && windows.iter().any(|w| touches(w, r));
    if let Some(r) = system_caret(focus).filter(caret).or_else(|| accessible_caret(focus).filter(caret)) {
        return Some(Spot::Caret(r));
    }
    let element = Element::focused();
    if let Some(r) = element.as_ref().and_then(Element::caret).filter(caret) {
        return Some(Spot::Caret(r));
    }
    let known = |r: &RECT| r.right > r.left && r.bottom > r.top && windows.iter().any(|w| touches(w, r));
    let accessible = || Accessible::field(focus.control).and_then(|(object, id)| object.location(id));
    element.and_then(|e| e.bounds()).filter(known).or_else(|| accessible().filter(known)).map(Spot::Field)
}

fn outline(window: HWND) -> RECT {
    let mut r = RECT::default();
    unsafe { GetWindowRect(window, &mut r) };
    r
}

/// Whether the upper left corner of `r` is in `window` or on its edge.
fn touches(window: &RECT, r: &RECT) -> bool {
    (window.left..=window.right).contains(&r.left) && (window.top..=window.bottom).contains(&r.top)
}

fn system_caret(focus: &Focus) -> Option<RECT> {
    let info = gui_info(focus.thread).filter(|i| !i.hwndCaret.is_null())?;
    let r = info.rcCaret;
    let mut p = POINT { x: r.left, y: r.top };
    unsafe { ClientToScreen(info.hwndCaret, &mut p) };
    Some(RECT { left: p.x, top: p.y, right: p.x + r.right - r.left, bottom: p.y + r.bottom - r.top })
}

fn accessible_caret(focus: &Focus) -> Option<RECT> {
    let r = Accessible::of(focus.control, OBJID_CARET)?.location(0)?;
    // What programs without a caret say.
    ((r.left, r.top) != (0, 0)).then_some(r)
}

/// An IAccessible. Its methods are numbered as in oleacc.h.
struct Accessible(Object);

enum Focused {
    Object(Accessible),
    Child(i32),
}

const IID_IACCESSIBLE: GUID = GUID::from_u128(0x618736e0_3c3d_11cf_810c_00aa00389b71);
const GET_NAME: usize = 10;
const GET_STATE: usize = 14;
const GET_FOCUS: usize = 18;
const LOCATION: usize = 22;

fn child(id: i32) -> VARIANT {
    let mut v = VARIANT::default();
    v.Anonymous.Anonymous.vt = VT_I4;
    v.Anonymous.Anonymous.Anonymous.lVal = id;
    v
}

impl Accessible {
    fn of(window: HWND, id: OBJECT_IDENTIFIER) -> Option<Accessible> {
        let get = |out| unsafe { AccessibleObjectFromWindow(window, id as u32, &IID_IACCESSIBLE, out) };
        Object::from(get).map(Accessible)
    }

    /// The innermost element with the focus: an object, or a part of it.
    fn field(window: HWND) -> Option<(Accessible, i32)> {
        let mut object = Accessible::of(window, OBJID_CLIENT)?;
        // The window answers with its focused child, which may do the same.
        for _ in 0..8 {
            match object.focused() {
                Some(Focused::Object(inner)) => object = inner,
                Some(Focused::Child(id)) => return Some((object, id)),
                None => break,
            }
        }
        Some((object, 0))
    }

    fn location(&self, id: i32) -> Option<RECT> {
        type F = unsafe extern "system" fn(*mut c_void, *mut i32, *mut i32, *mut i32, *mut i32, VARIANT) -> HRESULT;
        let (mut x, mut y, mut w, mut h) = (0, 0, 0, 0);
        let hr = unsafe { self.0.method::<F>(LOCATION)(self.0.raw(), &mut x, &mut y, &mut w, &mut h, child(id)) };
        (hr == 0).then_some(RECT { left: x, top: y, right: x + w, bottom: y + h })
    }

    /// Chromium starts describing a page when asked for a name.
    fn show_interest(&self) {
        type F = unsafe extern "system" fn(*mut c_void, VARIANT, *mut BSTR) -> HRESULT;
        let mut name = null();
        unsafe {
            self.0.method::<F>(GET_NAME)(self.0.raw(), child(0), &mut name);
            SysFreeString(name);
        }
    }

    fn state(&self, id: i32) -> u32 {
        type F = unsafe extern "system" fn(*mut c_void, VARIANT, *mut VARIANT) -> HRESULT;
        let mut state = VARIANT::default();
        let hr = unsafe { self.0.method::<F>(GET_STATE)(self.0.raw(), child(id), &mut state) };
        let state = unsafe { state.Anonymous.Anonymous };
        if hr == 0 && state.vt == VT_I4 {
            unsafe { state.Anonymous.lVal as u32 }
        } else {
            0
        }
    }

    fn focused(&self) -> Option<Focused> {
        type F = unsafe extern "system" fn(*mut c_void, *mut VARIANT) -> HRESULT;
        let mut found = VARIANT::default();
        let hr = unsafe { self.0.method::<F>(GET_FOCUS)(self.0.raw(), &mut found) };
        let found = unsafe { found.Anonymous.Anonymous };
        match found.vt {
            _ if hr != 0 => None,
            VT_I4 => Some(Focused::Child(unsafe { found.Anonymous.lVal })),
            VT_DISPATCH => {
                let dispatch = Object::from(|out| {
                    unsafe { *out = found.Anonymous.pdispVal };
                    0
                })?;
                dispatch.query(&IID_IACCESSIBLE).map(|o| Focused::Object(Accessible(o)))
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_are_told_from_text_boxes() {
        let window = |class: *const u16, style| unsafe {
            CreateWindowExW(0, class, null(), style, 0, 0, 50, 50, null_mut(), null_mut(), null_mut(), null())
        };
        let (list, text) = (window(w!("ListBox"), WS_POPUP), window(w!("Edit"), WS_POPUP));
        let password = window(w!("Edit"), WS_POPUP | ES_PASSWORD as u32);
        assert!(is_list(list) && !is_list(text) && !is_list(null_mut()));
        assert!(is_password_box(password) && !is_password_box(text) && !is_password_box(list));
        // Ordinary windows are where the popup is.
        assert!(!is_above_all(text) && !is_above_all(null_mut()));
        for window in [list, text, password] {
            unsafe { DestroyWindow(window) };
        }
    }
}
