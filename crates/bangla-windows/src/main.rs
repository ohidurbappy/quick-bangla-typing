//! Type Bangla in any Windows program.
//!
//! Two threads. `hook` sees every key and must answer at once: it owns the
//! typing state (`composer`) and the engine. This one owns the windows
//! (`popup`, `tray`) and does whatever may take a while. Converting the
//! clipboard (`convert`) may take longer still, and gets a thread each time.
//! The window with the tools (`tools`) has its own while it is open.
#![windows_subsystem = "windows"]

mod clipboard;
mod com;
mod composer;
mod convert;
mod draw;
mod focus;
mod hook;
mod keys;
mod package;
mod popup;
mod store;
mod theme;
mod tools;
mod tray;
mod uia;

use crate::composer::View;
use crate::convert::Conversion;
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
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HWND, LPARAM, LRESULT, POINT, WPARAM,
};
use windows_sys::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Registry::HKEY_CURRENT_USER;
use windows_sys::Win32::System::RemoteDesktop::{WTSRegisterSessionNotification, NOTIFY_FOR_THIS_SESSION};
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// The language model, part of the program.
static MODEL: &[u8] = include_bytes!("../../../model/bangla.model");

// Messages to the main window. The first is also sent by another instance, with
// wparam 1, or 0 by version 1.0.0, which says nothing about who started it.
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
/// There is a new `convert::REPORT`.
const CONVERTED: u32 = WM_APP + 8;

/// Someone started the installed program by hand and expects to see it.
const WELCOME: u32 = WM_APP + 9;

/// The timer that runs while the clipboard is being converted.
const SLOW: usize = 1;
/// A conversion that takes longer than this is worth a word to the user.
const SLOW_MS: u32 = 1500;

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
    /// A thread is converting the clipboard.
    converting: bool,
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
    // Whoever starts it by hand wants to type Bangla now.
    let by_hand = std::env::args().nth(1).as_deref() != Some(store::AT_STARTUP) && !package::started_with_windows();
    // Held until the process ends.
    let mutex = unsafe { CreateMutexW(null(), 0, w!("BanglaKeyboardSingleInstance")) };
    if !mutex.is_null() && unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        // Or this would count as the running one while it shows its message.
        unsafe { CloseHandle(mutex) };
        if by_hand {
            meet_the_other(unsafe { FindWindowW(CLASS, null()) });
        }
        return;
    }
    let store = Store::open();
    let saved = store.settings();
    let mut settings = saved.unwrap_or_default();
    if by_hand {
        settings.bangla = true;
    }

    theme::dark_menus();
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
    let app = App { store, settings, tray, hook, converting: false, taskbar_created };
    app.save_settings();
    APP.set(Some(app));
    if package::family().is_some() {
        package::come_back_after_updates();
        if by_hand {
            to_app(WELCOME, saved.is_none() as usize, 0);
        }
    }

    let mut msg = MSG::default();
    unsafe {
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    shut_down();
}

/// Another instance is running, and `window` is its main window.
fn meet_the_other(window: HWND) {
    // A downloaded copy, perhaps an old one, that starts with Windows would keep
    // the installed one from ever running.
    if package::family().is_some() && !window.is_null() && !package::owns(window) {
        tray::error(
            "Another copy of Bangla Keyboard is running, one that was downloaded.\n\n\
             Click its icon near the clock with the right button, turn off \u{201C}Start with Windows\u{201D} and \
             choose \u{201C}Quit\u{201D}. Then open this one again. It goes on with your settings and learned words.",
        );
        return;
    }
    unsafe {
        // This process may come to the front, and the other one is to.
        AllowSetForegroundWindow(ASFW_ANY);
        PostMessageW(window, ALREADY_RUNNING, 1, 0);
    }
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
        CONVERTED => converted(window),
        WM_TIMER if wparam == SLOW => {
            KillTimer(window, SLOW);
            with(|a| {
                if a.converting {
                    a.tray.balloon("Converting\u{2026}", "You will be told when it is ready to paste.");
                }
            });
        }
        // The first time, how it works. Later, what else it can do.
        WELCOME if wparam != 0 => {
            if let Some(settings) = with(|a| a.settings) {
                dialog(|| tray::help(&settings));
            }
        }
        WELCOME => open_tools(),
        // An entry in the Start menu that only points at the clock looks broken.
        ALREADY_RUNNING if wparam != 0 && package::family().is_some() => open_tools(),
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
        // Also when the Store installs an update, which waits for this to end.
        WM_ENDSESSION if wparam != 0 => {
            shut_down();
            DestroyWindow(window);
        }
        WM_SETTINGCHANGE if theme::is_about_colors(lparam) => theme::dark_menus(),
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
                popup::show(Panel::View(frame.view), frame.word, frame.version, &place);
                return;
            }
        }
    }
    popup::hide_words();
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
            popup::show(Panel::Mode { bangla }, None, 0, &place);
        }
    }
}

fn open_menu(window: HWND, at: POINT) {
    let exe = std::env::current_exe().unwrap_or_default();
    let starts = match package::family() {
        Some(_) => package::startup().is_some_and(package::Startup::is_on),
        None => store::starts_with_windows(HKEY_CURRENT_USER, &exe),
    };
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
        Some(Choice::Tools) => open_tools(),
        Some(Choice::Convert(conversion)) => convert(window, conversion),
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

fn open_tools() {
    if let Some(store) = with(|a| a.store.clone()) {
        tools::open(move || store.learned());
    }
}

/// Convert the clipboard without keeping the messages waiting. One at a time.
fn convert(window: HWND, conversion: Conversion) {
    with(|a| {
        if a.converting {
            a.tray.balloon("Still converting\u{2026}", "Choose again when the last conversion is done.");
            return;
        }
        a.converting = true;
        unsafe { SetTimer(window, SLOW, SLOW_MS, None) };
        // From the disk: it lacks at most the last few seconds of typing, and
        // the engine that has them must not be kept from the keyboard. Turning
        // learning off does not stop the use of what was learned.
        let learned = if conversion == Conversion::BanglishToBangla { a.store.learned() } else { String::new() };
        std::thread::spawn(move || {
            let report = convert::run(conversion, &learned);
            *lock(&convert::REPORT) = Some(report);
            to_app(CONVERTED, 0, 0);
        });
    });
}

fn converted(window: HWND) {
    unsafe { KillTimer(window, SLOW) };
    with(|a| {
        a.converting = false;
        if let Some(report) = lock(&convert::REPORT).take() {
            a.tray.balloon(report.title, &report.text);
        }
    });
}

/// One dialog at a time.
fn dialog(show: impl FnOnce()) {
    if !DIALOG_OPEN.replace(true) {
        show();
        DIALOG_OPEN.set(false);
    }
}

fn toggle_startup(exe: PathBuf, on: bool) {
    if package::family().is_some() {
        let problem = match package::set_startup(on) {
            Some(state) if state.is_on() == on => return,
            Some(package::Startup::OffByUser) => "Turn it on in the settings of Windows, under Apps, Startup.",
            Some(package::Startup::Managed(_)) => "Your organization manages this setting.",
            _ => "Try again in the settings of Windows, under Apps, Startup.",
        };
        dialog(|| tray::error(&format!("Windows did not change the setting.\n\n{problem}")));
        return;
    }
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
