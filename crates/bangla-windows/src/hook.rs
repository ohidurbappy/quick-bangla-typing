//! The thread that sees the keyboard. It owns the engine and nothing that can
//! block, because every key press on the system waits for it.

use crate::composer::{Composer, Reaction, View};
use crate::focus::{self, Focus};
use crate::keys::{self, Shortcut};
use crate::{lock, to_app, Settings, MODEL};
use bangla_core::Engine;
use std::cell::RefCell;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::{mpsc, Mutex};
use std::thread::JoinHandle;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::{
    GetCurrentThread, GetCurrentThreadId, SetThreadPriority, THREAD_PRIORITY_HIGHEST,
};
use windows_sys::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetKeyboardLayout;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// Learned words are saved this long after the first unsaved change.
const SAVE_DELAY_MS: u32 = 3000;

/// Tells this thread to show what changed. Posted by the thread to itself, so
/// that keys arriving in a burst are taken first and drawn once.
const REFRESH: u32 = WM_APP + 100;
const COMMAND: u32 = WM_APP + 101;

/// What the rest of the program can ask of this thread.
pub enum Command {
    Toggle,
    SetShortcut(Shortcut),
    SetLearning(bool),
    ForgetLearned,
    /// Entry `index` of the frame with `version` was clicked.
    Pick {
        version: u32,
        index: usize,
    },
    /// The focus during `epoch` turned out to be in a password field.
    Protect {
        epoch: u32,
    },
    /// The desktop was locked, and keys may have been released unseen.
    ReleaseKeys,
    Quit,
}

/// What the popup shows.
#[derive(Clone, Default)]
pub struct Frame {
    pub view: View,
    pub version: u32,
    pub epoch: u32,
}

pub static FRAME: Mutex<Option<Frame>> = Mutex::new(None);
/// Learned words waiting to be written to disk.
pub static UNSAVED: Mutex<Option<String>> = Mutex::new(None);
/// The popup, so that clicks on it are not taken for clicks elsewhere.
pub static POPUP: AtomicIsize = AtomicIsize::new(0);

struct Typist {
    composer: Composer,
    engine: Engine,
    shortcut: Shortcut,
    focus: Focus,
    /// The epoch whose focus was looked at.
    seen_epoch: u32,
    shown_version: u32,
    refreshing: bool,
    save_timer: usize,
    keyboard: HHOOK,
    mouse: HHOOK,
    events: [HWINEVENTHOOK; 2],
}

thread_local! {
    static TYPIST: RefCell<Option<Typist>> = const { RefCell::new(None) };
}

/// Run `f` unless the state is in use, which only a re-entrant callback finds.
fn with<R>(f: impl FnOnce(&mut Typist) -> R) -> Option<R> {
    TYPIST.with(|t| t.try_borrow_mut().ok()?.as_mut().map(f))
}

pub struct Handle {
    thread: JoinHandle<String>,
    id: u32,
    commands: mpsc::Sender<Command>,
}

impl Handle {
    /// `None` if Windows refuses the hook.
    pub fn start(settings: &Settings, learned: String) -> Option<Handle> {
        let (on, learning, shortcut) = (settings.bangla, settings.learning, settings.shortcut);
        let (commands, inbox) = mpsc::channel();
        let (ready, started) = mpsc::channel();
        let thread = std::thread::spawn(move || {
            let mut engine = Engine::new(MODEL).expect("the built-in model is valid");
            engine.import_user(&learned);
            let typist = Typist::new(Composer::new(on, learning), engine, shortcut);
            let hooked = !typist.keyboard.is_null();
            TYPIST.set(Some(typist));
            // The message queue exists now: installing hooks created it.
            let _ = ready.send(hooked.then(|| unsafe { GetCurrentThreadId() }));
            if hooked {
                run(inbox);
            }
            TYPIST.take().map(Typist::finish).unwrap_or_default()
        });
        let id = started.recv().ok()??;
        Some(Handle { thread, id, commands })
    }

    pub fn send(&self, command: Command) {
        if self.commands.send(command).is_ok() {
            unsafe { PostThreadMessageW(self.id, COMMAND, 0, 0) };
        }
    }

    /// Unhook, and return everything learned.
    pub fn stop(self) -> Option<String> {
        self.send(Command::Quit);
        self.thread.join().ok()
    }
}

fn run(inbox: mpsc::Receiver<Command>) {
    let mut msg = MSG::default();
    while unsafe { GetMessageW(&mut msg, null_mut(), 0, 0) } > 0 {
        match msg.message {
            REFRESH => {
                with(Typist::refresh);
            }
            COMMAND => {
                for command in inbox.try_iter() {
                    if matches!(command, Command::Quit) {
                        return;
                    }
                    let inputs = with(|t| t.obey(command)).unwrap_or_default();
                    keys::send(&inputs);
                }
            }
            WM_TIMER => {
                with(Typist::save);
            }
            _ => unsafe {
                DispatchMessageW(&msg);
            },
        }
    }
}

unsafe extern "system" fn on_key(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let info = &*(lparam as *const KBDLLHOOKSTRUCT);
        if info.dwExtraInfo != keys::OWN_INPUT {
            let (swallow, inputs) = with(|t| t.key(info)).unwrap_or_default();
            // Sent from inside the hook: Windows holds back later keys until it
            // returns, so none can overtake the text.
            keys::send(&inputs);
            if swallow {
                return 1;
            }
        }
    }
    CallNextHookEx(null_mut(), code, wparam, lparam)
}

unsafe extern "system" fn on_mouse(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let pressed = matches!(wparam as u32, WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN);
    if code == HC_ACTION as i32 && pressed {
        let info = &*(lparam as *const MSLLHOOKSTRUCT);
        if WindowFromPoint(info.pt) as isize != POPUP.load(Ordering::Relaxed) {
            with(|t| {
                t.composer.reset();
                t.changed();
            });
        }
    }
    CallNextHookEx(null_mut(), code, wparam, lparam)
}

unsafe extern "system" fn on_focus(_: HWINEVENTHOOK, event: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {
    with(|t| {
        if event == EVENT_SYSTEM_FOREGROUND {
            t.rehook();
        }
        t.check_focus();
        t.changed();
    });
}

impl Typist {
    fn new(composer: Composer, engine: Engine, shortcut: Shortcut) -> Typist {
        let watch =
            |event| unsafe { SetWinEventHook(event, event, null_mut(), Some(on_focus), 0, 0, WINEVENT_OUTOFCONTEXT) };
        unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST) };
        Typist {
            seen_epoch: composer.epoch().wrapping_sub(1),
            shown_version: composer.version(),
            composer,
            engine,
            shortcut,
            focus: Focus::default(),
            refreshing: false,
            save_timer: 0,
            keyboard: hook(WH_KEYBOARD_LL, on_key),
            mouse: null_mut(),
            events: [watch(EVENT_SYSTEM_FOREGROUND), watch(EVENT_OBJECT_FOCUS)],
        }
    }

    fn key(&mut self, info: &KBDLLHOOKSTRUCT) -> (bool, Vec<keys::Input>) {
        if keys::is_release(info) {
            return (self.composer.key_up(keys::code(info)), Vec::new());
        }
        self.check_focus();
        let layout = unsafe { GetKeyboardLayout(self.focus.thread) };
        let down = keys::read(info, self.shortcut, layout);
        let was_on = self.composer.is_on();
        let reaction = self.composer.key_down(down, &mut self.engine);
        if self.composer.is_on() != was_on {
            to_app(crate::MODE_CHANGED, !was_on as usize, 1);
        }
        (reaction.swallow, self.carry_out(&reaction, info))
    }

    fn obey(&mut self, command: Command) -> Vec<keys::Input> {
        let reaction = match command {
            Command::Toggle => {
                let on = !self.composer.is_on();
                let reaction = self.composer.set_on(on, &mut self.engine);
                to_app(crate::MODE_CHANGED, on as usize, 0);
                reaction
            }
            Command::SetShortcut(shortcut) => {
                self.shortcut = shortcut;
                return Vec::new();
            }
            Command::SetLearning(on) => {
                self.composer.learning = on;
                return Vec::new();
            }
            Command::ForgetLearned => {
                self.engine.import_user("");
                self.save();
                return Vec::new();
            }
            Command::Pick { version, index } => self.composer.pick(version, index, &mut self.engine),
            Command::Protect { epoch } if epoch == self.composer.epoch() => self.composer.protect(),
            Command::ReleaseKeys => {
                self.composer.release_all_keys();
                self.rehook();
                Reaction::default()
            }
            Command::Protect { .. } | Command::Quit => return Vec::new(),
        };
        self.carry_out(&reaction, &KBDLLHOOKSTRUCT::default())
    }

    fn carry_out(&mut self, reaction: &Reaction, trigger: &KBDLLHOOKSTRUCT) -> Vec<keys::Input> {
        if reaction.learned && self.save_timer == 0 {
            self.save_timer = unsafe { SetTimer(null_mut(), 0, SAVE_DELAY_MS, None) };
        }
        self.changed();
        keys::batch(&reaction.send, trigger)
    }

    /// Notice that the caret went to another control, and stay out of password
    /// boxes and our own windows.
    fn check_focus(&mut self) {
        if !self.composer.is_on() {
            return;
        }
        let focus = Focus::current();
        if focus != self.focus {
            self.focus = focus;
            self.composer.reset();
        }
        if self.composer.epoch() != self.seen_epoch {
            if focus.is_ours() || focus::is_password_box(focus.control) {
                self.composer.protect();
            }
            self.seen_epoch = self.composer.epoch();
        }
    }

    fn changed(&mut self) {
        let stale =
            self.composer.version() != self.shown_version || self.composer.has_context() == self.mouse.is_null();
        if stale && !self.refreshing {
            self.refreshing = unsafe { PostThreadMessageW(GetCurrentThreadId(), REFRESH, 0, 0) } != 0;
        }
    }

    fn refresh(&mut self) {
        self.refreshing = false;
        // Clicks matter only while there is something they could invalidate.
        if self.composer.has_context() && self.mouse.is_null() {
            self.mouse = hook(WH_MOUSE_LL, on_mouse);
        } else if !self.composer.has_context() {
            unhook(&mut self.mouse);
        }
        if self.composer.version() != self.shown_version {
            self.shown_version = self.composer.version();
            let view = self.composer.view(&self.engine);
            *lock(&FRAME) = Some(Frame { view, version: self.shown_version, epoch: self.composer.epoch() });
            to_app(crate::FRAME_READY, 0, 0);
        }
    }

    /// Windows drops a hook without notice if it was ever late, so renew it now
    /// and then. The new one comes first: there is no moment without any.
    fn rehook(&mut self) {
        let new = hook(WH_KEYBOARD_LL, on_key);
        if !new.is_null() {
            unhook(&mut self.keyboard);
            self.keyboard = new;
        }
    }

    fn save(&mut self) {
        if self.save_timer != 0 {
            unsafe { KillTimer(null_mut(), self.save_timer) };
            self.save_timer = 0;
        }
        *lock(&UNSAVED) = Some(self.engine.export_user());
        to_app(crate::SAVE_LEARNED, 0, 0);
    }

    fn finish(mut self) -> String {
        unhook(&mut self.keyboard);
        unhook(&mut self.mouse);
        for event in self.events {
            unsafe { UnhookWinEvent(event) };
        }
        self.engine.export_user()
    }
}

fn hook(kind: WINDOWS_HOOK_ID, f: unsafe extern "system" fn(i32, WPARAM, LPARAM) -> LRESULT) -> HHOOK {
    unsafe { SetWindowsHookExW(kind, Some(f), GetModuleHandleW(std::ptr::null()), 0) }
}

fn unhook(hook: &mut HHOOK) {
    if !hook.is_null() {
        unsafe { UnhookWindowsHookEx(*hook) };
        *hook = null_mut();
    }
}
