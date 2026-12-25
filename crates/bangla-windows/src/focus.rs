//! Where typing goes: the focused control, whether it is a password field, and
//! where its caret is on the screen.

use std::ffi::c_void;
use std::ptr::{null, null_mut};
use windows_sys::core::{BSTR, GUID, HRESULT};
use windows_sys::Win32::Foundation::{SysFreeString, HWND, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::ClientToScreen;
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

/// The quick check, for classic edit controls.
pub fn is_password_box(control: HWND) -> bool {
    let style = unsafe { GetWindowLongW(control, GWL_STYLE) };
    if style & ES_PASSWORD == 0 {
        return false;
    }
    // The bit means something else to controls that are not text boxes.
    let mut name = [0u16; 64];
    let n = unsafe { GetClassNameW(control, name.as_mut_ptr(), name.len() as i32) };
    String::from_utf16_lossy(&name[..n as usize]).to_ascii_lowercase().contains("edit")
}

/// The slow check, for browsers and everything else that draws its own fields.
/// It waits for the other program, so never call it from a hook. `None` means
/// ask again: a browser describes its pages only once somebody has shown an
/// interest, and says the page is busy until then.
pub fn is_password_field(control: HWND) -> Option<bool> {
    if unsafe { IsHungAppWindow(control) } != 0 {
        return None;
    }
    let Some(mut object) = Accessible::of(control, OBJID_CLIENT) else { return Some(false) };
    // The window answers with its focused child, which may do the same.
    for _ in 0..8 {
        match object.focused() {
            Some(Focused::Object(inner)) => object = inner,
            Some(Focused::Child(id)) if id != 0 => return Some(object.state(id) & STATE_SYSTEM_PROTECTED != 0),
            _ => break,
        }
    }
    let state = object.state(0);
    if state & STATE_SYSTEM_BUSY != 0 {
        object.show_interest();
        return None;
    }
    Some(state & STATE_SYSTEM_PROTECTED != 0)
}

/// The caret in screen coordinates, from whichever interface admits to one.
pub fn caret(focus: &Focus) -> Option<RECT> {
    if unsafe { IsHungAppWindow(focus.control) } != 0 {
        return None;
    }
    let visible = |r: &RECT| r.bottom - r.top > 3 && (r.left, r.top) != (0, 0);
    let system = || {
        let info = gui_info(focus.thread).filter(|i| !i.hwndCaret.is_null())?;
        let r = info.rcCaret;
        let mut p = POINT { x: r.left, y: r.top };
        unsafe { ClientToScreen(info.hwndCaret, &mut p) };
        Some(RECT { left: p.x, top: p.y, right: p.x + r.right - r.left, bottom: p.y + r.bottom - r.top })
    };
    let accessible = || Accessible::of(focus.control, OBJID_CARET)?.location();
    system().filter(visible).or_else(|| accessible().filter(visible))
}

/// An IAccessible, never null. windows-sys has no COM interfaces, so methods are called by
/// their position in the interface, as numbered in oleacc.h.
struct Accessible(*mut c_void);

enum Focused {
    Object(Accessible),
    Child(i32),
}

const IID_IACCESSIBLE: GUID = GUID::from_u128(0x618736e0_3c3d_11cf_810c_00aa00389b71);
const QUERY_INTERFACE: usize = 0;
const RELEASE: usize = 2;
const GET_NAME: usize = 10;
const GET_STATE: usize = 14;
const GET_FOCUS: usize = 18;
const LOCATION: usize = 22;

/// Method `index` of a COM object, as a function of type `F`.
unsafe fn method<F: Copy>(object: *mut c_void, index: usize) -> F {
    let table = *(object as *const *const *const c_void);
    std::mem::transmute_copy(&*table.add(index))
}

fn child(id: i32) -> VARIANT {
    let mut v = VARIANT::default();
    v.Anonymous.Anonymous.vt = VT_I4;
    v.Anonymous.Anonymous.Anonymous.lVal = id;
    v
}

impl Accessible {
    fn of(window: HWND, id: OBJECT_IDENTIFIER) -> Option<Accessible> {
        let mut object = null_mut();
        let hr = unsafe { AccessibleObjectFromWindow(window, id as u32, &IID_IACCESSIBLE, &mut object) };
        (hr >= 0 && !object.is_null()).then_some(Accessible(object))
    }

    fn location(&self) -> Option<RECT> {
        type F = unsafe extern "system" fn(*mut c_void, *mut i32, *mut i32, *mut i32, *mut i32, VARIANT) -> HRESULT;
        let (mut x, mut y, mut w, mut h) = (0, 0, 0, 0);
        let hr = unsafe { method::<F>(self.0, LOCATION)(self.0, &mut x, &mut y, &mut w, &mut h, child(0)) };
        (hr == 0).then_some(RECT { left: x, top: y, right: x + w, bottom: y + h })
    }

    /// Chromium starts describing a page when asked for a name.
    fn show_interest(&self) {
        type F = unsafe extern "system" fn(*mut c_void, VARIANT, *mut BSTR) -> HRESULT;
        let mut name = null();
        unsafe {
            method::<F>(self.0, GET_NAME)(self.0, child(0), &mut name);
            SysFreeString(name);
        }
    }

    fn state(&self, id: i32) -> u32 {
        type F = unsafe extern "system" fn(*mut c_void, VARIANT, *mut VARIANT) -> HRESULT;
        let mut state = VARIANT::default();
        let hr = unsafe { method::<F>(self.0, GET_STATE)(self.0, child(id), &mut state) };
        let state = unsafe { state.Anonymous.Anonymous };
        if hr == 0 && state.vt == VT_I4 {
            unsafe { state.Anonymous.lVal as u32 }
        } else {
            0
        }
    }

    fn focused(&self) -> Option<Focused> {
        type F = unsafe extern "system" fn(*mut c_void, *mut VARIANT) -> HRESULT;
        type Query = unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT;
        let mut found = VARIANT::default();
        let hr = unsafe { method::<F>(self.0, GET_FOCUS)(self.0, &mut found) };
        let found = unsafe { found.Anonymous.Anonymous };
        match found.vt {
            _ if hr != 0 => None,
            VT_I4 => Some(Focused::Child(unsafe { found.Anonymous.lVal })),
            VT_DISPATCH if !unsafe { found.Anonymous.pdispVal }.is_null() => {
                let dispatch = Accessible(unsafe { found.Anonymous.pdispVal });
                let mut object = null_mut();
                unsafe { method::<Query>(dispatch.0, QUERY_INTERFACE)(dispatch.0, &IID_IACCESSIBLE, &mut object) };
                (!object.is_null()).then_some(Focused::Object(Accessible(object)))
            }
            _ => None,
        }
    }
}

impl Drop for Accessible {
    fn drop(&mut self) {
        type F = unsafe extern "system" fn(*mut c_void) -> u32;
        unsafe { method::<F>(self.0, RELEASE)(self.0) };
    }
}
