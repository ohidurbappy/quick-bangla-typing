//! Type Bangla in any Windows program.
//!
//! Two threads. `hook` sees every key and must answer at once: it owns the
//! typing state (`composer`) and the engine. This one owns the windows
//! (`popup`, `tray`) and does whatever may take a while.
#![windows_subsystem = "windows"]

mod composer;
mod draw;
mod focus;
mod hook;
mod keys;
mod popup;
mod store;
mod tray;

use crate::composer::View;
use crate::draw::Panel;
use crate::focus::Focus;
use crate::hook::Command;
use crate::popup::Place;
use crate::store::{Settings, Store};
use crate::tray::{Choice, Tray};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use windows_sys::core::{w, PCWSTR};
use windows_sys::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Registry::HKEY_CURRENT_USER;
use windows_sys::Win32::System::RemoteDesktop::{WTSRegisterSessionNotification, NOTIFY_FOR_THIS_SESSION};
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// The language model, part of the program.
static MODEL: &[u8] = include_bytes!("../../../model/bangla.model");

// Messages to the main window. The first is also sent by another instance.
const ALREADY_RUNNING: u32 = WM_APP + 1;
const TRAY: u32 = WM_APP + 2;
/// There is a new `hook::FRAME`.
const FRAME_READY: u32 = WM_APP + 3;
/// Bangla is on if wparam is; the shortcut did it if lparam is set.
const MODE_CHANGED: u32 = WM_APP + 4;
/// There is a new `hook::UNSAVED`.
const SAVE_LEARNED: u32 = WM_APP + 5;
/// Entry lparam of the frame with version wparam was clicked.
const PICKED: u32 = WM_APP + 6;
/// The popup has been up for a moment: long enough for apps to catch up.
const SETTLED: u32 = WM_APP + 7;

const CLASS: PCWSTR = w!("BanglaKeyboardMain");

static WINDOW: AtomicIsize = AtomicIsize::new(0);

/// Post a message to the main window, from any thread.
fn to_app(message: u32, wparam: WPARAM, lparam: LPARAM) {
    unsafe { PostMessageW(WINDOW.load(Ordering::Relaxed) as HWND, message, wparam, lparam) };
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

struct App {
    store: Store,
    settings: Settings,
    tray: Tray,
    hook: hook::Handle,
    taskbar_created: u32,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    /// The epoch whose focus is known not to be a password field.
    static CLEARED: Cell<Option<u32>> = const { Cell::new(None) };
    static DIALOG_OPEN: Cell<bool> = const { Cell::new(false) };
}

/// Never keep the state borrowed while a dialog or menu is up, or while waiting
/// for another program: messages arrive in the meantime.
fn with<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok()?.as_mut().map(f))
}

fn main() {
    // Held until the process ends.
    let mutex = unsafe { CreateMutexW(null(), 0, w!("BanglaKeyboardSingleInstance")) };
    if !mutex.is_null() && unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        unsafe { PostMessageW(FindWindowW(CLASS, null()), ALREADY_RUNNING, 0, 0) };
        return;
    }
    let store = Store::open();
    let saved = store.settings();
    let mut settings = saved.unwrap_or_default();
    // Whoever starts it by hand wants to type Bangla now.
    if std::env::args().nth(1).as_deref() != Some(store::AT_STARTUP) {
        settings.bangla = true;
    }

    unsafe { CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) };
    let window = create_window();
    WINDOW.store(window as isize, Ordering::Relaxed);
    popup::create();
    let Some(hook) = hook::Handle::start(&settings, store.learned()) else {
        tray::error("Windows did not allow Bangla Keyboard to read the keyboard.");
        return;
    };
    let mut tray = Tray::new(window);
    tray.update(&settings);
    if saved.is_none() {
        tray.balloon("Bangla Keyboard is on", "Type Bangla by sound in any program. Ctrl+Space switches to English.");
    }
    let taskbar_created = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
    let app = App { store, settings, tray, hook, taskbar_created };
    app.save_settings();
    APP.set(Some(app));

    let mut msg = MSG::default();
    unsafe {
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    shut_down();
}

/// Invisible, but top-level: only such windows are told that Explorer
/// restarted or that the user is signing out.
fn create_window() -> HWND {
    unsafe {
        let instance = GetModuleHandleW(null());
        let info = WNDCLASSW {
            lpfnWndProc: Some(on_message),
            hInstance: instance,
            lpszClassName: CLASS,
            ..Default::default()
        };
        RegisterClassW(&info);
        let title = w!("Bangla Keyboard");
        let window = CreateWindowExW(0, CLASS, title, WS_POPUP, 0, 0, 0, 0, null_mut(), null_mut(), instance, null());
        WTSRegisterSessionNotification(window, NOTIFY_FOR_THIS_SESSION);
        window
    }
}

/// Unhook, save and remove the icon. Safe to call twice.
fn shut_down() {
    popup::hide();
    if let Some(App { store, settings, tray, hook, .. }) = APP.take() {
        drop(tray);
        if let Some(learned) = hook.stop() {
            let _ = store.save_learned(&learned);
        }
        let _ = store.save_settings(settings);
    }
}

unsafe extern "system" fn on_message(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        FRAME_READY => show_frame(),
        SETTLED => {
            let epoch = lock(&hook::FRAME).as_ref().map(|f| f.epoch);
            if !epoch.is_some_and(in_password_field) {
                popup::settle();
            }
        }
        MODE_CHANGED => mode_changed(wparam != 0, lparam != 0),
        SAVE_LEARNED => {
            with(App::save_learned);
        }
        PICKED => {
            with(|a| a.hook.send(Command::Pick { version: wparam as u32, index: lparam as usize }));
        }
        ALREADY_RUNNING => {
            with(|a| a.tray.balloon("Bangla Keyboard is already running", "Its icon is near the clock."));
        }
        TRAY => match tray::event(wparam, lparam) {
            Some(tray::Event::Toggle) => {
                with(|a| a.hook.send(Command::Toggle));
            }
            Some(tray::Event::Menu(at)) => open_menu(window, at),
            None => {}
        },
        WM_WTSSESSION_CHANGE if wparam as u32 == WTS_SESSION_UNLOCK => {
            with(|a| a.hook.send(Command::ReleaseKeys));
        }
        WM_ENDSESSION if wparam != 0 => shut_down(),
        WM_DISPLAYCHANGE => {
            with(|a| a.tray.update(&a.settings));
        }
        WM_CLOSE => {
            DestroyWindow(window);
        }
        WM_DESTROY => PostQuitMessage(0),
        _ => {
            if with(|a| a.taskbar_created == message) == Some(true) {
                with(|a| a.tray.update(&a.settings));
            }
            return DefWindowProcW(window, message, wparam, lparam);
        }
    }
    0
}

fn show_frame() {
    let latest = || lock(&hook::FRAME).clone().unwrap_or_default();
    let frame = latest();
    if frame.view != View::Hidden {
        if in_password_field(frame.epoch) {
            return;
        }
        if let Some(place) = Place::find() {
            // Asking other programs took time, and there may be news.
            let frame = latest();
            if frame.view != View::Hidden {
                popup::show(Panel::View(frame.view), frame.version, &place);
                return;
            }
        }
    }
    popup::hide();
}

/// Look at the focused field, once per epoch, and stop composing if it holds a
/// password.
fn in_password_field(epoch: u32) -> bool {
    if CLEARED.get() == Some(epoch) {
        return false;
    }
    match focus::is_password_field(Focus::current().control) {
        Some(true) => {
            with(|a| a.hook.send(Command::Protect { epoch }));
            return true;
        }
        Some(false) => CLEARED.set(Some(epoch)),
        // Asked again with the next letter, or when the popup has settled.
        None => {}
    }
    false
}

fn mode_changed(bangla: bool, by_shortcut: bool) {
    with(|a| {
        a.settings.bangla = bangla;
        a.tray.update(&a.settings);
        a.save_settings();
    });
    // The tray icon may be tucked away, so say it where the user is looking.
    if by_shortcut {
        if let Some(place) = Place::find() {
            popup::show(Panel::Mode { bangla }, 0, &place);
        }
    }
}

fn open_menu(window: HWND, at: POINT) {
    let exe = std::env::current_exe().unwrap_or_default();
    let starts = store::starts_with_windows(HKEY_CURRENT_USER, &exe);
    let Some(settings) = with(|a| a.settings) else { return };
    match tray::menu(window, at, &settings, starts) {
        None => {}
        Some(Choice::Toggle) => {
            with(|a| a.hook.send(Command::Toggle));
        }
        Some(Choice::Shortcut(shortcut)) => {
            with(|a| {
                a.settings.shortcut = shortcut;
                a.hook.send(Command::SetShortcut(shortcut));
                a.tray.update(&a.settings);
                a.save_settings();
            });
        }
        Some(Choice::Learning) => {
            with(|a| {
                a.settings.learning = !a.settings.learning;
                a.hook.send(Command::SetLearning(a.settings.learning));
                a.save_settings();
            });
        }
        Some(Choice::Forget) => dialog(|| {
            if tray::confirm_forget(window) {
                with(|a| a.hook.send(Command::ForgetLearned));
            }
        }),
        Some(Choice::Startup) => toggle_startup(exe, !starts),
        Some(Choice::Help) => dialog(|| tray::help(&settings)),
        Some(Choice::Quit) => unsafe {
            DestroyWindow(window);
        },
    }
}

/// One dialog at a time.
fn dialog(show: impl FnOnce()) {
    if !DIALOG_OPEN.replace(true) {
        show();
        DIALOG_OPEN.set(false);
    }
}

fn toggle_startup(exe: PathBuf, on: bool) {
    if let Err(e) = store::start_with_windows(HKEY_CURRENT_USER, &exe, on) {
        dialog(|| tray::error(&format!("Windows did not save the setting.\n\n{e}")));
    }
}

impl App {
    fn save_settings(&self) {
        self.report(self.store.save_settings(self.settings));
    }

    fn save_learned(&mut self) {
        if let Some(words) = lock(&hook::UNSAVED).take() {
            self.report(self.store.save_learned(&words));
        }
    }

    fn report(&self, saved: std::io::Result<()>) {
        if let Err(e) = saved {
            self.tray.balloon("Could not save your settings or learned words", &e.to_string());
        }
    }
}
