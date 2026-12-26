//! windows-sys has no COM interfaces, so methods are called by their position in
//! the interface, as numbered in the headers of the Windows SDK.

use std::ffi::c_void;
use std::ptr::null_mut;
use windows_sys::core::{GUID, HRESULT};

const QUERY_INTERFACE: usize = 0;
const RELEASE: usize = 2;

/// A COM object, never null. Released when dropped.
pub struct Object(*mut c_void);

impl Object {
    /// What `get` puts into its argument, if it succeeds and there is something.
    pub fn from(get: impl FnOnce(*mut *mut c_void) -> HRESULT) -> Option<Object> {
        let mut object = null_mut();
        let result = get(&mut object);
        // Owned from here on, even if the call claims to have failed.
        let object = (!object.is_null()).then(|| Object(object));
        object.filter(|_| result >= 0)
    }

    pub fn raw(&self) -> *mut c_void {
        self.0
    }

    /// Method `index`, as a function of type `F`, whose first argument is `raw`.
    ///
    /// # Safety
    /// The object must have a method of that type in that place.
    pub unsafe fn method<F: Copy>(&self, index: usize) -> F {
        let table = *(self.0 as *const *const *const c_void);
        std::mem::transmute_copy(&*table.add(index))
    }

    pub fn query(&self, interface: &GUID) -> Option<Object> {
        type F = unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT;
        Object::from(|out| unsafe { self.method::<F>(QUERY_INTERFACE)(self.0, interface, out) })
    }
}

impl Drop for Object {
    fn drop(&mut self) {
        type F = unsafe extern "system" fn(*mut c_void) -> u32;
        unsafe { self.method::<F>(RELEASE)(self.0) };
    }
}
