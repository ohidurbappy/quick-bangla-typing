//! What is different when Windows installed the program, as it does for the
//! Microsoft Store: where its files are, and how it starts with Windows. A copy
//! that was only downloaded has no package, and nothing here applies to it.

use crate::com::Object;
use std::ffi::c_void;
use std::path::PathBuf;
use std::ptr::null_mut;
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use windows_sys::core::{s, w, GUID, HRESULT, PCWSTR};
use windows_sys::Win32::Foundation::{CloseHandle, HWND};
use windows_sys::Win32::Storage::Packaging::Appx::{GetCurrentPackageFamilyName, GetPackageFamilyName};
use windows_sys::Win32::System::Com::CoIncrementMTAUsage;
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};
use windows_sys::Win32::System::Recovery::{
    RegisterApplicationRestart, RESTART_NO_CRASH, RESTART_NO_HANG, RESTART_NO_REBOOT,
};
use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
use windows_sys::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;

/// As in packaging/windows/AppxManifest.xml.
const TASK: &str = "BanglaKeyboard";

/// The name by which Windows knows the package, if there is one.
pub fn family() -> Option<&'static str> {
    static FAMILY: OnceLock<Option<String>> = OnceLock::new();
    let ask = || name_from(|length, name| unsafe { GetCurrentPackageFamilyName(length, name) });
    FAMILY.get_or_init(ask).as_deref()
}

/// Whether the program that `window` belongs to is of the same package.
pub fn owns(window: HWND) -> bool {
    let mut id = 0;
    let process = unsafe {
        GetWindowThreadProcessId(window, &mut id);
        OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, id)
    };
    if process.is_null() {
        return false;
    }
    let other = name_from(|length, name| unsafe { GetPackageFamilyName(process, length, name) });
    unsafe { CloseHandle(process) };
    other.as_deref() == family()
}

fn name_from(ask: impl FnOnce(*mut u32, *mut u16) -> u32) -> Option<String> {
    let mut name = [0u16; 128];
    let mut length = name.len() as u32;
    let error = ask(&mut length, name.as_mut_ptr());
    // The length includes the zero at the end.
    (error == 0 && length > 1).then(|| String::from_utf16_lossy(&name[..length as usize - 1]))
}

/// The Store closes the program to update it. Have Windows start it again, as
/// quietly as after signing in, but not after a restart of the computer: that
/// is for the user to say.
pub fn come_back_after_updates() {
    let quietly: Vec<u16> = crate::store::AT_STARTUP.encode_utf16().chain([0]).collect();
    unsafe { RegisterApplicationRestart(quietly.as_ptr(), RESTART_NO_CRASH | RESTART_NO_HANG | RESTART_NO_REBOOT) };
}

/// The folder that Windows removes together with the program.
pub fn data_folder() -> Option<PathBuf> {
    let packages = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Packages");
    Some(packages.join(family()?).join("LocalState"))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Startup {
    Off,
    On,
    /// Turned off in the settings of Windows, and only to be turned on there.
    OffByUser,
    /// The administrator has decided, one way or the other.
    Managed(bool),
}

impl Startup {
    pub fn is_on(self) -> bool {
        matches!(self, Startup::On | Startup::Managed(true))
    }

    fn from_state(state: i32) -> Startup {
        match state {
            1 => Startup::OffByUser,
            2 => Startup::On,
            3 => Startup::Managed(false),
            4 => Startup::Managed(true),
            _ => Startup::Off,
        }
    }
}

/// Whether the package starts with Windows. `None` if Windows does not say.
pub fn startup() -> Option<Startup> {
    apart(|| state_of(&task()?))
}

/// Ask Windows to start the package or not to, and return what it made of that.
pub fn set_startup(on: bool) -> Option<Startup> {
    apart(move || {
        let task = task()?;
        if on {
            return get::<i32>(&finished(call(&task, TASK_REQUEST_ENABLE)?)?, OPERATION_RESULT)
                .map(Startup::from_state);
        }
        type F = unsafe extern "system" fn(*mut c_void) -> HRESULT;
        (unsafe { task.method::<F>(TASK_DISABLE)(task.raw()) } >= 0).then(|| state_of(&task))?
    })
}

/// Whether Windows started the package by itself.
pub fn started_with_windows() -> bool {
    const STARTUP_TASK: i32 = 1020;
    family().is_some()
        && apart(|| {
            let app = factory(w!("Windows.ApplicationModel.AppInstance"), &IID_APP_INSTANCE_STATICS)?;
            get::<i32>(&call(&app, APP_GET_ACTIVATION)?, ACTIVATION_KIND)
        }) == Some(STARTUP_TASK)
}

const IID_APP_INSTANCE_STATICS: GUID = GUID::from_u128(0x9d11e77f_9ea6_47af_a6ec_46784c5ba254);
const IID_STARTUP_TASK_STATICS: GUID = GUID::from_u128(0xee5b60bd_a148_41a7_b26e_e8b88a1e62f8);
const IID_ASYNC_INFO: GUID = GUID::from_u128(0x00000036_0000_0000_c000_000000000046);

// As numbered in windows.applicationmodel.h, windows.foundation.h and asyncinfo.h.
const APP_GET_ACTIVATION: usize = 7;
const ACTIVATION_KIND: usize = 6;
const TASKS_GET: usize = 7;
const TASK_REQUEST_ENABLE: usize = 6;
const TASK_DISABLE: usize = 7;
const TASK_STATE: usize = 8;
const ASYNC_STATUS: usize = 7;
const OPERATION_RESULT: usize = 8;

/// On a thread of its own, where nothing that Windows does in the meantime can
/// wait for a message that this program is not reading.
fn apart<T: Send + 'static>(f: impl FnOnce() -> Option<T> + Send + 'static) -> Option<T> {
    // The apartment for such threads, open from the first call to the end of the
    // program. If the last thread closed it, a call that starts at that moment
    // would fail with CO_E_SERVER_STOPPING.
    static READY: OnceLock<bool> = OnceLock::new();
    let ready = *READY.get_or_init(|| unsafe { CoIncrementMTAUsage(&mut null_mut()) } >= 0);
    if !ready {
        return None;
    }
    std::thread::spawn(f).join().ok()?
}

fn task() -> Option<Object> {
    type F = unsafe extern "system" fn(*mut c_void, Text, *mut *mut c_void) -> HRESULT;
    let tasks = factory(w!("Windows.ApplicationModel.StartupTask"), &IID_STARTUP_TASK_STATICS)?;
    let name: Vec<u16> = TASK.encode_utf16().chain([0]).collect();
    let operation = with_text(name.as_ptr(), |name| {
        Object::from(|out| unsafe { tasks.method::<F>(TASKS_GET)(tasks.raw(), name, out) })
    })?;
    call(&finished(operation)?, OPERATION_RESULT)
}

fn state_of(task: &Object) -> Option<Startup> {
    get::<i32>(task, TASK_STATE).map(Startup::from_state)
}

/// Wait for an asynchronous operation, and return it if it succeeded.
fn finished(operation: Object) -> Option<Object> {
    const STARTED: i32 = 0;
    const COMPLETED: i32 = 1;
    let info = operation.query(&IID_ASYNC_INFO)?;
    let start = Instant::now();
    loop {
        match get::<i32>(&info, ASYNC_STATUS)? {
            STARTED if start.elapsed() < Duration::from_secs(2) => std::thread::sleep(Duration::from_millis(2)),
            COMPLETED => return Some(operation),
            _ => return None,
        }
    }
}

/// Call a method that only returns an object.
fn call(object: &Object, index: usize) -> Option<Object> {
    type F = unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT;
    Object::from(|out| unsafe { object.method::<F>(index)(object.raw(), out) })
}

/// Call a method that only returns a number or the like.
fn get<T: Default + Copy>(object: &Object, index: usize) -> Option<T> {
    let mut value = T::default();
    let method = unsafe { object.method::<unsafe extern "system" fn(*mut c_void, *mut T) -> HRESULT>(index) };
    (unsafe { method(object.raw(), &mut value) } >= 0).then_some(value)
}

/// An HSTRING.
type Text = *mut c_void;

/// A function of the Windows Runtime, which windows-sys leaves out.
fn runtime<F: Copy>(name: *const u8) -> Option<F> {
    unsafe {
        let library = LoadLibraryExW(w!("combase.dll"), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
        let function = GetProcAddress(library, name)?;
        Some(std::mem::transmute_copy(&function))
    }
}

fn with_text<R>(text: PCWSTR, f: impl FnOnce(Text) -> Option<R>) -> Option<R> {
    type Create = unsafe extern "system" fn(PCWSTR, u32, *mut Text) -> HRESULT;
    type Delete = unsafe extern "system" fn(Text) -> HRESULT;
    let (create, delete) =
        (runtime::<Create>(s!("WindowsCreateString"))?, runtime::<Delete>(s!("WindowsDeleteString"))?);
    let mut string = null_mut();
    unsafe {
        let length = (0..).take_while(|&i| *text.add(i) != 0).count() as u32;
        if create(text, length, &mut string) < 0 {
            return None;
        }
        let result = f(string);
        delete(string);
        result
    }
}

fn factory(class: PCWSTR, interface: &GUID) -> Option<Object> {
    type F = unsafe extern "system" fn(Text, *const GUID, *mut *mut c_void) -> HRESULT;
    let get = runtime::<F>(s!("RoGetActivationFactory"))?;
    with_text(class, |class| Object::from(|out| unsafe { get(class, interface, out) }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Tests have no package, so Windows must say no, and not crash.
    #[test]
    fn a_downloaded_copy_has_no_package() {
        assert_eq!((family(), data_folder()), (None, None));
        assert_eq!((startup(), set_startup(true), set_startup(false)), (None, None, None));
        assert!(!started_with_windows());
        // The desktop is Explorer's, which has none either.
        let desktop = unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetShellWindow() };
        assert!(desktop.is_null() || owns(desktop));
        assert!(!owns(null_mut()));
    }

    /// Everything up to the point where Windows asks for the package.
    #[test]
    fn windows_knows_the_classes() {
        let (app, task) = ("Windows.ApplicationModel.AppInstance\0", "Windows.ApplicationModel.StartupTask\0");
        for (class, interface) in [(app, IID_APP_INSTANCE_STATICS), (task, IID_STARTUP_TASK_STATICS)] {
            let class: &'static [u16] = Vec::leak(class.encode_utf16().collect());
            assert!(apart(move || factory(class.as_ptr(), &interface).map(|_| ())).is_some());
        }
    }

    #[test]
    fn states_are_told_apart() {
        let on = [0, 1, 2, 3, 4].map(|state| Startup::from_state(state).is_on());
        assert_eq!(on, [false, false, true, false, true]);
        assert_eq!(Startup::from_state(1), Startup::OffByUser);
    }

    #[test]
    fn the_manifest_has_the_task() {
        let manifest = include_str!("../../../packaging/windows/AppxManifest.xml");
        assert!(manifest.contains(&format!("TaskId=\"{TASK}\"")));
        assert!(manifest.contains(&format!("uap10:Parameters=\"{}\"", crate::store::AT_STARTUP)));
    }
}
