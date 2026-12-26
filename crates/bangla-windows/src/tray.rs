//! The icon in the notification area, its menu, and the dialogs it opens.

use crate::convert::Conversion;
use crate::draw;
use crate::keys::Shortcut;
use crate::store::Settings;
use crate::TRAY;
use bangla_core::bijoy::Fonts;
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
    Tools,
    Convert(Conversion),
    Learning,
    Forget,
    Startup,
    Help,
    Quit,
}

/// Menu commands are 1 plus an index into this.
const CHOICES: [Choice; 15] = [
    Choice::Toggle,
    Choice::Tools,
    Choice::Learning,
    Choice::Forget,
    Choice::Startup,
    Choice::Help,
    Choice::Quit,
    Choice::Shortcut(Shortcut::CtrlSpace),
    Choice::Shortcut(Shortcut::F12),
    Choice::Shortcut(Shortcut::CtrlAltB),
    Choice::Shortcut(Shortcut::None),
    Choice::Convert(Conversion::BijoyToUnicode),
    Choice::Convert(Conversion::UnicodeToBijoy(Fonts::Newer)),
    Choice::Convert(Conversion::UnicodeToBijoy(Fonts::Older)),
    Choice::Convert(Conversion::BanglishToBangla),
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
        let menu = build(settings, starts_with_windows);
        // Without the focus, the menu would not close on a click elsewhere.
        SetForegroundWindow(window);
        let flags = TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON;
        let id = TrackPopupMenuEx(menu, flags, at.x, at.y, window, null());
        DestroyMenu(menu);
        CHOICES.get((id as usize).wrapping_sub(1)).copied()
    }
}

fn build(settings: &Settings, starts_with_windows: bool) -> HMENU {
    unsafe {
        let menu = CreatePopupMenu();
        let shortcuts = CreatePopupMenu();
        let conversions = CreatePopupMenu();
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
        add(menu, Choice::Tools, false, "&Tools\u{2026}");
        let convert = |conversion, label| add(conversions, Choice::Convert(conversion), false, label);
        convert(Conversion::BijoyToUnicode, "&Bijoy to Unicode");
        convert(Conversion::UnicodeToBijoy(Fonts::Newer), "&Unicode to Bijoy");
        convert(Conversion::UnicodeToBijoy(Fonts::Older), "Unicode to Bijoy (&older fonts)");
        convert(Conversion::BanglishToBangla, "B&anglish to Bangla");
        AppendMenuW(menu, MF_POPUP, conversions as usize, w!("&Convert clipboard"));
        line();
        add(menu, Choice::Learning, settings.learning, "&Learn from my typing");
        add(menu, Choice::Forget, false, "&Forget learned words\u{2026}");
        line();
        add(menu, Choice::Startup, starts_with_windows, "&Start with Windows");
        add(menu, Choice::Help, false, "&Help");
        line();
        add(menu, Choice::Quit, false, "&Quit");
        menu
    }
}

pub fn confirm_forget(owner: HWND) -> bool {
    let buttons = [TASKDIALOG_BUTTON { nButtonID: IDYES, pszButtonText: w!("&Forget them") }];
    let config = TASKDIALOGCONFIG {
        cbSize: size_of::<TASKDIALOGCONFIG>() as u32,
        hwndParent: owner,
        dwFlags: TDF_ALLOW_DIALOG_CANCELLATION,
        dwCommonButtons: TDCBF_CANCEL_BUTTON,
        pszWindowTitle: w!("Bangla Keyboard"),
        Anonymous1: TASKDIALOGCONFIG_0 { pszMainIcon: TD_WARNING_ICON },
        pszMainInstruction: w!("Forget the words learned from your typing?"),
        pszContent: w!("This includes every choice you made between spellings. It cannot be undone."),
        cButtons: buttons.len() as u32,
        pButtons: buttons.as_ptr(),
        nDefaultButton: IDCANCEL,
        ..Default::default()
    };
    let mut pressed = 0;
    unsafe { TaskDialogIndirect(&config, &mut pressed, null_mut(), null_mut()) >= 0 && pressed == IDYES }
}

const HELP: &str = "\
Type a word the way it sounds: ami tomake bhalobashi becomes আমি তোমাকে ভালোবাসি. \
The letters show as you type, and the word you choose takes their place.\n\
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
The menu of the অ icon near the clock has tools for finished text: Bijoy, English letters to Bangla, wrong \
characters, numbers and dates.\n\
\n\
Click the icon to switch between Bangla and English.";

const PRIVACY: &str = "\
Private by design: this program sends nothing anywhere and logs no keystrokes. It saves only your settings and, \
while \u{201C}Learn from my typing\u{201D} is on, the Bangla words you write and how you spell them. Password \
fields are left alone where Windows can tell them apart.\n\
\n\
The clipboard is read only when you choose \u{201C}Convert clipboard\u{201D}, and not if it is marked as private. \
The clipboard history of Windows, if on, keeps the result and may sync it.";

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
        cxWidth: 360,
        ..Default::default()
    };
    unsafe { TaskDialogIndirect(&config, null_mut(), null_mut(), null_mut()) };
}

pub fn error(text: &str) {
    unsafe { MessageBoxW(null_mut(), wide(text).as_ptr(), w!("Bangla Keyboard"), MB_OK | MB_ICONERROR) };
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The choices and access keys of a menu, and of the menus in it.
    fn walk(menu: HMENU, choices: &mut Vec<Choice>) {
        let mut keys = Vec::new();
        for at in 0..unsafe { GetMenuItemCount(menu) } {
            let mut label = [0u16; 100];
            let n = unsafe { GetMenuStringW(menu, at as u32, label.as_mut_ptr(), 100, MF_BYPOSITION) };
            let label = String::from_utf16_lossy(&label[..n as usize]);
            keys.extend(
                label.split_once('&').and_then(|(_, rest)| rest.chars().next()).map(|c| c.to_ascii_lowercase()),
            );
            let inner = unsafe { GetSubMenu(menu, at) };
            if !inner.is_null() {
                walk(inner, choices);
            } else if !label.is_empty() {
                choices.push(CHOICES[unsafe { GetMenuItemID(menu, at) } as usize - 1]);
            }
        }
        let all = keys.len();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), all, "an access key is used twice");
    }

    #[test]
    fn menu_is_complete() {
        let menu = build(&Settings::default(), false);
        let mut found = Vec::new();
        walk(menu, &mut found);
        unsafe { DestroyMenu(menu) };
        assert_eq!(found.len(), CHOICES.len());
        assert!(CHOICES.iter().all(|c| found.contains(c)));
    }
}
