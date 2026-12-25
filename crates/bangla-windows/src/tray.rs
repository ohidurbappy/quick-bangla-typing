//! The icon in the notification area, its menu, and the dialogs it opens.

use crate::draw;
use crate::keys::Shortcut;
use crate::store::Settings;
use crate::TRAY;
use std::ptr::{null, null_mut};
use windows_sys::core::w;
use windows_sys::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Toggle,
    Shortcut(Shortcut),
    Learning,
    Forget,
    Startup,
    Help,
    Quit,
}

/// Menu commands are 1 plus an index into this.
const CHOICES: [Choice; 10] = [
    Choice::Toggle,
    Choice::Learning,
    Choice::Forget,
    Choice::Startup,
    Choice::Help,
    Choice::Quit,
    Choice::Shortcut(Shortcut::CtrlSpace),
    Choice::Shortcut(Shortcut::F12),
    Choice::Shortcut(Shortcut::CtrlAltB),
    Choice::Shortcut(Shortcut::None),
];

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn copy_into(field: &mut [u16], text: &str) {
    let last = field.len() - 1;
    for (to, from) in field[..last].iter_mut().zip(text.encode_utf16()) {
        *to = from;
    }
}

/// What a tray message means: the icon was clicked, or its menu asked for.
pub enum Event {
    Toggle,
    Menu(POINT),
}

pub fn event(wparam: WPARAM, lparam: LPARAM) -> Option<Event> {
    const NIN_KEYSELECT: u32 = NIN_SELECT | 1;
    match lparam as u32 & 0xFFFF {
        NIN_SELECT | NIN_KEYSELECT => Some(Event::Toggle),
        WM_CONTEXTMENU => Some(Event::Menu(POINT { x: wparam as i16 as i32, y: (wparam >> 16) as i16 as i32 })),
        _ => None,
    }
}

pub struct Tray {
    window: HWND,
    icon: HICON,
}

impl Tray {
    pub fn new(window: HWND) -> Tray {
        Tray { window, icon: null_mut() }
    }

    fn data(&self, flags: u32) -> NOTIFYICONDATAW {
        NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.window,
            uID: 1,
            uFlags: flags,
            uCallbackMessage: TRAY,
            hIcon: self.icon,
            ..Default::default()
        }
    }

    /// Show the current mode, adding the icon if the taskbar does not have it.
    pub fn update(&mut self, settings: &Settings) {
        let previous = self.icon;
        self.icon = draw::mode_icon(unsafe { GetSystemMetrics(SM_CXSMICON) }, settings.bangla);
        let mut data = self.data(NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP);
        let mode = if settings.bangla { "Bangla" } else { "English" };
        let tip = match settings.shortcut {
            Shortcut::None => format!("Bangla Keyboard: {mode}"),
            shortcut => format!("Bangla Keyboard: {mode} ({} switches)", shortcut.name()),
        };
        copy_into(&mut data.szTip, &tip);
        unsafe {
            if Shell_NotifyIconW(NIM_MODIFY, &data) == 0 {
                Shell_NotifyIconW(NIM_ADD, &data);
                data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
                Shell_NotifyIconW(NIM_SETVERSION, &data);
            }
            if !previous.is_null() {
                DestroyIcon(previous);
            }
        }
    }

    pub fn balloon(&self, title: &str, text: &str) {
        let mut data = self.data(NIF_INFO);
        copy_into(&mut data.szInfoTitle, title);
        copy_into(&mut data.szInfo, text);
        data.dwInfoFlags = NIIF_USER | NIIF_NOSOUND;
        unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) };
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        unsafe {
            Shell_NotifyIconW(NIM_DELETE, &self.data(0));
            DestroyIcon(self.icon);
        }
    }
}

/// Returns when the user has chosen or gone elsewhere.
pub fn menu(window: HWND, at: POINT, settings: &Settings, starts_with_windows: bool) -> Option<Choice> {
    unsafe {
        let menu = CreatePopupMenu();
        let shortcuts = CreatePopupMenu();
        let add = |menu: HMENU, choice: Choice, checked: bool, label: &str| {
            let id = CHOICES.iter().position(|&c| c == choice).map_or(0, |i| i + 1);
            let flags = MF_STRING | if checked { MF_CHECKED } else { MF_UNCHECKED };
            AppendMenuW(menu, flags, id, wide(label).as_ptr());
        };
        let line = || AppendMenuW(menu, MF_SEPARATOR, 0, null());
        for shortcut in Shortcut::ALL {
            add(shortcuts, Choice::Shortcut(shortcut), shortcut == settings.shortcut, shortcut.name());
        }
        let toggle = match settings.shortcut {
            Shortcut::None => "&Bangla".to_string(),
            shortcut => format!("&Bangla\t{}", shortcut.name()),
        };
        add(menu, Choice::Toggle, settings.bangla, &toggle);
        AppendMenuW(menu, MF_POPUP, shortcuts as usize, w!("Switch &with"));
        line();
        add(menu, Choice::Learning, settings.learning, "&Learn from my typing");
        add(menu, Choice::Forget, false, "&Forget learned words\u{2026}");
        line();
        add(menu, Choice::Startup, starts_with_windows, "&Start with Windows");
        add(menu, Choice::Help, false, "&Help");
        line();
        add(menu, Choice::Quit, false, "&Quit");

        // Without the focus, the menu would not close on a click elsewhere.
        SetForegroundWindow(window);
        let flags = TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON;
        let id = TrackPopupMenuEx(menu, flags, at.x, at.y, window, null());
        DestroyMenu(menu);
        CHOICES.get((id as usize).wrapping_sub(1)).copied()
    }
}

pub fn confirm_forget(owner: HWND) -> bool {
    let text = w!("Forget every word and choice learned from your typing?\n\nThis cannot be undone.");
    unsafe { MessageBoxW(owner, text, w!("Bangla Keyboard"), MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2) == IDYES }
}

const HELP: &str = "\
Type a word the way it sounds: ami tomake bhalobashi becomes আমি তোমাকে ভালোবাসি.\n\
\n\
Space  \u{2013}  write the highlighted word and a space\n\
Enter  \u{2013}  write it and press Enter\n\
Tab  \u{2013}  write it and nothing else\n\
1 to 7, or a click  \u{2013}  write that word\n\
\u{2191} \u{2193}  \u{2013}  highlight another word\n\
Esc  \u{2013}  keep the English letters\n\
. and $  \u{2013}  । and ৳\n\
\n\
Capitals choose the letter: t ত, T ট, d দ, D ড, n ন, N ণ, S শ, Sh ষ, R ড়. \
Also ng ং, ^ ঁ, rri ঋ, and ` keeps two letters from joining.\n\
\n\
Click the অ icon near the clock to switch between Bangla and English.";

const PRIVACY: &str = "\
Private by design: nothing leaves this computer, and your keystrokes are not logged. All that is saved is your \
settings and, while \u{201C}Learn from my typing\u{201D} is on, the Bangla words you write and how you \
spell them. Password fields are left alone where Windows can tell them apart.";

pub fn help(settings: &Settings) {
    let shortcut = match settings.shortcut {
        Shortcut::None => String::new(),
        shortcut => format!(" {} does the same.", shortcut.name()),
    };
    let content = wide(&format!("{HELP}{shortcut}"));
    let footer = wide(PRIVACY);
    let config = TASKDIALOGCONFIG {
        cbSize: size_of::<TASKDIALOGCONFIG>() as u32,
        dwFlags: TDF_ALLOW_DIALOG_CANCELLATION,
        dwCommonButtons: TDCBF_CLOSE_BUTTON,
        pszWindowTitle: w!("Bangla Keyboard"),
        pszMainInstruction: w!("Typing Bangla in any program"),
        pszContent: content.as_ptr(),
        pszFooter: footer.as_ptr(),
        Anonymous2: TASKDIALOGCONFIG_1 { pszFooterIcon: TD_SHIELD_ICON },
        cxWidth: 300,
        ..Default::default()
    };
    unsafe { TaskDialogIndirect(&config, null_mut(), null_mut(), null_mut()) };
}

pub fn error(text: &str) {
    unsafe { MessageBoxW(null_mut(), wide(text).as_ptr(), w!("Bangla Keyboard"), MB_OK | MB_ICONERROR) };
}
