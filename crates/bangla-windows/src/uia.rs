//! UI Automation: the way to ask programs that draw their own text boxes, such
//! as the Start menu, Settings and most new apps, where the caret is.

use crate::com::Object;
use std::cell::OnceCell;
use std::ffi::c_void;
use std::ptr::null_mut;
use windows_sys::core::{GUID, HRESULT};
use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER, SAFEARRAY};
use windows_sys::Win32::System::Ole::{SafeArrayDestroy, SafeArrayGetElement, SafeArrayGetLBound, SafeArrayGetUBound};

/// How long another program may keep us waiting. Windows would allow it 20
/// seconds.
const PATIENCE_MS: u32 = 250;

const CUI_AUTOMATION_8: GUID = GUID::from_u128(0xe22ad333_b25f_460c_83d0_0581107395c9);
const IID_IUI_AUTOMATION_2: GUID = GUID::from_u128(0x34723aff_0c9d_49d0_9896_7ab52df8cd8a);
const TEXT_PATTERN: i32 = 10014;
const TEXT_PATTERN_2: i32 = 10024;
const START: i32 = 0;
const END: i32 = 1;
const CHARACTER: i32 = 0;

// As numbered in uiautomationclient.h.
const GET_FOCUSED_ELEMENT: usize = 8;
const PUT_CONNECTION_TIMEOUT: usize = 61;
const PUT_TRANSACTION_TIMEOUT: usize = 63;
const ELEMENT_GET_PATTERN: usize = 16;
const ELEMENT_BOUNDS: usize = 43;
const TEXT_GET_SELECTION: usize = 5;
const TEXT_GET_CARET: usize = 10;
const RANGES_ELEMENT: usize = 4;
const RANGE_CLONE: usize = 3;
const RANGE_BOUNDS: usize = 10;
const RANGE_MOVE_ENDPOINT: usize = 14;

type Get = unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT;
type GetAt = unsafe extern "system" fn(*mut c_void, i32, *mut *mut c_void) -> HRESULT;

thread_local! {
    /// `None` if Windows does not have it.
    static AUTOMATION: OnceCell<Option<Object>> = const { OnceCell::new() };
}

fn create() -> Option<Object> {
    type Put = unsafe extern "system" fn(*mut c_void, u32) -> HRESULT;
    let automation = Object::from(|out| unsafe {
        CoCreateInstance(&CUI_AUTOMATION_8, null_mut(), CLSCTX_INPROC_SERVER, &IID_IUI_AUTOMATION_2, out)
    })?;
    for timeout in [PUT_CONNECTION_TIMEOUT, PUT_TRANSACTION_TIMEOUT] {
        unsafe { automation.method::<Put>(timeout)(automation.raw(), PATIENCE_MS) };
    }
    Some(automation)
}

/// The element with the focus, in whichever program has it.
pub struct Element(Object);

impl Element {
    /// May wait for the other program. COM must be ready on this thread.
    pub fn focused() -> Option<Element> {
        AUTOMATION.with(|a| {
            let a = a.get_or_init(create).as_ref()?;
            Object::from(|out| unsafe { a.method::<Get>(GET_FOCUSED_ELEMENT)(a.raw(), out) }).map(Element)
        })
    }

    pub fn bounds(&self) -> Option<RECT> {
        type F = unsafe extern "system" fn(*mut c_void, *mut RECT) -> HRESULT;
        let mut r = RECT::default();
        let hr = unsafe { self.0.method::<F>(ELEMENT_BOUNDS)(self.0.raw(), &mut r) };
        (hr >= 0 && r.right > r.left && r.bottom > r.top).then_some(r)
    }

    fn pattern(&self, id: i32) -> Option<Object> {
        Object::from(|out| unsafe { self.0.method::<GetAt>(ELEMENT_GET_PATTERN)(self.0.raw(), id, out) })
    }

    pub fn caret(&self) -> Option<RECT> {
        let exact = || caret_range(&self.pattern(TEXT_PATTERN_2)?);
        let selected = || selection(&self.pattern(TEXT_PATTERN)?);
        exact().and_then(|r| caret_in(&r)).or_else(|| caret_in(&selected()?))
    }
}

fn caret_range(text: &Object) -> Option<Object> {
    type F = unsafe extern "system" fn(*mut c_void, *mut i32, *mut *mut c_void) -> HRESULT;
    let mut active = 0;
    Object::from(|out| unsafe { text.method::<F>(TEXT_GET_CARET)(text.raw(), &mut active, out) })
}

/// The selected text, or an empty range where the caret is.
fn selection(text: &Object) -> Option<Object> {
    let ranges = Object::from(|out| unsafe { text.method::<Get>(TEXT_GET_SELECTION)(text.raw(), out) })?;
    Object::from(|out| unsafe { ranges.method::<GetAt>(RANGES_ELEMENT)(ranges.raw(), 0, out) })
}

/// The caret at the start of `range`. An empty range has no size in most
/// programs, so look at the letter before it, which was just typed, or else at
/// the one after it.
fn caret_in(range: &Object) -> Option<RECT> {
    let left = |r: RECT| RECT { right: r.left + 1, ..r };
    let right = |r: RECT| RECT { left: r.right - 1, ..r };
    let beside = |endpoint, count| {
        let range = Object::from(|out| unsafe { range.method::<Get>(RANGE_CLONE)(range.raw(), out) })?;
        move_endpoint(&range, endpoint, count).then(|| rectangles(&range))
    };
    rectangles(range)
        .first()
        .copied()
        .map(left)
        .or_else(|| beside(START, -1)?.last().copied().map(right))
        .or_else(|| beside(END, 1)?.first().copied().map(left))
}

fn move_endpoint(range: &Object, endpoint: i32, count: i32) -> bool {
    type F = unsafe extern "system" fn(*mut c_void, i32, i32, i32, *mut i32) -> HRESULT;
    let mut moved = 0;
    let hr = unsafe { range.method::<F>(RANGE_MOVE_ENDPOINT)(range.raw(), endpoint, CHARACTER, count, &mut moved) };
    hr >= 0 && moved == count
}

/// One for each line of text in the range that is on the screen.
fn rectangles(range: &Object) -> Vec<RECT> {
    type F = unsafe extern "system" fn(*mut c_void, *mut *mut SAFEARRAY) -> HRESULT;
    let mut array = null_mut();
    let hr = unsafe { range.method::<F>(RANGE_BOUNDS)(range.raw(), &mut array) };
    if array.is_null() {
        return Vec::new();
    }
    let numbers = if hr >= 0 { numbers(array) } else { Vec::new() };
    unsafe { SafeArrayDestroy(array) };
    let rectangle = |r: &[f64]| {
        let [x, y, w, h] = [r[0], r[1], r[2], r[3]];
        RECT { left: x as i32, top: y as i32, right: (x + w) as i32, bottom: (y + h) as i32 }
    };
    numbers.chunks_exact(4).map(rectangle).filter(|r| r.bottom > r.top).collect()
}

fn numbers(array: *const SAFEARRAY) -> Vec<f64> {
    let (mut first, mut last) = (0, -1);
    unsafe {
        SafeArrayGetLBound(array, 1, &mut first);
        SafeArrayGetUBound(array, 1, &mut last);
    }
    let get = |i: i32| {
        let mut n = 0.0f64;
        (unsafe { SafeArrayGetElement(array, &i, (&raw mut n).cast()) } >= 0).then_some(n)
    };
    (first..=last).map_while(get).collect()
}
