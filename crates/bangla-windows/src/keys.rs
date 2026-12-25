//! Between Windows key events and `composer::Key`, and text back to Windows.

use crate::composer::{Key, KeyDown, Out};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::{KBDLLHOOKSTRUCT, LLKHF_EXTENDED, LLKHF_UP};

pub type Input = INPUT;

/// Marks input sent by this program, so that the hook lets it through.
pub const OWN_INPUT: usize = 0x424B_4259;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shortcut {
    CtrlSpace,
    F12,
    CtrlAltB,
    None,
}

impl Shortcut {
    pub const ALL: [Shortcut; 4] = [Shortcut::CtrlSpace, Shortcut::F12, Shortcut::CtrlAltB, Shortcut::None];

    pub fn name(self) -> &'static str {
        match self {
            Shortcut::CtrlSpace => "Ctrl+Space",
            Shortcut::F12 => "F12",
            Shortcut::CtrlAltB => "Ctrl+Alt+B",
            Shortcut::None => "None",
        }
    }

    fn matches(self, vk: VIRTUAL_KEY, held: Held) -> bool {
        let plain = !held.shift && !held.win;
        match self {
            Shortcut::CtrlSpace => vk == VK_SPACE && plain && held.ctrl && !held.alt,
            Shortcut::F12 => vk == VK_F12 && plain && !held.ctrl && !held.alt,
            Shortcut::CtrlAltB => vk == b'B' as u16 && plain && held.ctrl && held.alt,
            Shortcut::None => false,
        }
    }
}

#[derive(Clone, Copy)]
struct Held {
    shift: bool,
    ctrl: bool,
    alt: bool,
    win: bool,
}

/// Down as far as the focused app knows: keys the hook swallows never count.
fn is_down(vk: VIRTUAL_KEY) -> bool {
    unsafe { GetAsyncKeyState(vk as i32) < 0 }
}

/// Pairs a release with its press. The virtual key will not do: with Shift or
/// Num Lock pressed in between, the numeric pad reports another one.
pub fn code(info: &KBDLLHOOKSTRUCT) -> u16 {
    match info.scanCode as u16 & 0xFF {
        0 => info.vkCode as u16,
        scan => 0x8000 | ((info.flags & LLKHF_EXTENDED) as u16) << 8 | scan,
    }
}

pub fn read(info: &KBDLLHOOKSTRUCT, shortcut: Shortcut, layout: HKL) -> KeyDown {
    let vk = info.vkCode as VIRTUAL_KEY;
    let held = Held {
        shift: is_down(VK_SHIFT),
        ctrl: is_down(VK_CONTROL),
        alt: is_down(VK_MENU),
        win: is_down(VK_LWIN) || is_down(VK_RWIN),
    };
    let caps = unsafe { GetKeyState(VK_CAPITAL as i32) & 1 != 0 };
    KeyDown {
        code: code(info),
        key: meaning(vk, info.scanCode, held.shift, caps, layout),
        chord: held.ctrl || held.alt || held.win,
        toggle: shortcut.matches(vk, held),
        already_down: is_down(vk),
    }
}

fn meaning(vk: VIRTUAL_KEY, scan: u32, shift: bool, caps: bool, layout: HKL) -> Key {
    match vk {
        VK_SPACE => Key::Space,
        VK_RETURN => Key::Enter,
        VK_TAB => Key::Tab,
        VK_ESCAPE => Key::Escape,
        VK_BACK => Key::Backspace,
        VK_UP => Key::Up,
        VK_DOWN => Key::Down,
        VK_CONTROL | VK_LCONTROL | VK_RCONTROL | VK_MENU | VK_LMENU | VK_RMENU | VK_LWIN | VK_RWIN => Key::Modifier,
        VK_PACKET => char::from_u32(scan).map_or(Key::Other, Key::Injected),
        VK_SHIFT | VK_LSHIFT | VK_RSHIFT | VK_CAPITAL | VK_NUMLOCK | VK_SCROLL | VK_SNAPSHOT | VK_PAUSE => Key::Neutral,
        VK_BROWSER_BACK..=VK_LAUNCH_APP2 | VK_SLEEP | VK_PROCESSKEY => Key::Neutral,
        // Unassigned codes, which other programs send to mask something.
        0x07 | 0xE8 | 0xFF => Key::Neutral,
        _ => character(vk, scan, shift, caps, layout).map_or(Key::Other, Key::Char),
    }
}

/// What the key types on the user's own layout.
fn character(vk: VIRTUAL_KEY, scan: u32, shift: bool, caps: bool, layout: HKL) -> Option<char> {
    let mut state = [0u8; 256];
    state[VK_SHIFT as usize] = (shift as u8) << 7;
    state[VK_CAPITAL as usize] = caps as u8;
    let mut text = [0u16; 8];
    // Without this flag, asking about a key would consume a pending dead key.
    const LEAVE_STATE_ALONE: u32 = 1 << 2;
    let n = unsafe {
        ToUnicodeEx(vk as u32, scan, state.as_ptr(), text.as_mut_ptr(), text.len() as i32, LEAVE_STATE_ALONE, layout)
    };
    let c = char::from_u32(text[0] as u32).filter(|c| !c.is_control())?;
    match n {
        // Case chooses the letter in Bangla (t ত, T ট), so Caps Lock left on
        // by accident must not: only Shift counts.
        1 if caps && c.is_ascii_alphabetic() => Some((c as u8 ^ 0x20) as char),
        1 => Some(c),
        // On layouts where these are dead keys they still build words.
        ..=-1 if matches!(c, '^' | '`') => Some(c),
        _ => None,
    }
}

/// Everything to be sent, as one batch, so that nothing comes in between.
pub fn batch(send: &[Out], trigger: &KBDLLHOOKSTRUCT) -> Vec<INPUT> {
    let mut inputs = Vec::new();
    let mut press = |vk, scan, flags| {
        for up in [0, KEYEVENTF_KEYUP] {
            let ki = KEYBDINPUT { wVk: vk, wScan: scan, dwFlags: flags | up, time: 0, dwExtraInfo: OWN_INPUT };
            inputs.push(INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki } });
        }
    };
    for out in send {
        match out {
            Out::Text(text) => text.encode_utf16().for_each(|unit| press(0, unit, KEYEVENTF_UNICODE)),
            Out::Backspace => press(VK_BACK, 0, 0),
            Out::Key => {
                let extended = if trigger.flags & LLKHF_EXTENDED != 0 { KEYEVENTF_EXTENDEDKEY } else { 0 };
                press(trigger.vkCode as u16, trigger.scanCode as u16, extended);
            }
        }
    }
    inputs
}

pub fn send(inputs: &[INPUT]) {
    if !inputs.is_empty() {
        unsafe { SendInput(inputs.len() as u32, inputs.as_ptr(), size_of::<INPUT>() as i32) };
    }
}

pub fn is_release(info: &KBDLLHOOKSTRUCT) -> bool {
    info.flags & LLKHF_UP != 0
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::LLKHF_INJECTED;

    fn layout() -> HKL {
        unsafe { GetKeyboardLayout(0) }
    }

    fn event(vk: u16, scan: u32, flags: u32) -> KBDLLHOOKSTRUCT {
        KBDLLHOOKSTRUCT { vkCode: vk as u32, scanCode: scan, flags, time: 0, dwExtraInfo: 0 }
    }

    #[test]
    fn letters_follow_shift_and_not_caps_lock() {
        let key = |shift, caps| meaning(b'T' as u16, 0x14, shift, caps, layout());
        assert_eq!(key(false, false), Key::Char('t'));
        assert_eq!(key(true, false), Key::Char('T'));
        assert_eq!(key(false, true), Key::Char('t'));
        assert_eq!(key(true, true), Key::Char('T'));
    }

    #[test]
    fn other_keys() {
        let key = |vk| meaning(vk, 0, false, false, layout());
        assert_eq!(key(VK_NUMPAD3), Key::Char('3'));
        assert_eq!(key(VK_LEFT), Key::Other);
        assert_eq!(key(VK_DELETE), Key::Other);
        assert_eq!(key(VK_F5), Key::Other);
        assert_eq!(key(VK_VOLUME_UP), Key::Neutral);
        assert_eq!(key(VK_LSHIFT), Key::Neutral);
        assert_eq!(key(VK_RCONTROL), Key::Modifier);
        assert_eq!(meaning(VK_PACKET, 'ক' as u32, false, false, layout()), Key::Injected('ক'));
    }

    #[test]
    fn shortcuts_need_exactly_their_modifiers() {
        let held = |ctrl, alt, shift| Held { ctrl, alt, shift, win: false };
        assert!(Shortcut::CtrlSpace.matches(VK_SPACE, held(true, false, false)));
        assert!(!Shortcut::CtrlSpace.matches(VK_SPACE, held(true, false, true)));
        assert!(!Shortcut::CtrlSpace.matches(VK_SPACE, held(false, false, false)));
        assert!(Shortcut::F12.matches(VK_F12, held(false, false, false)));
        assert!(!Shortcut::F12.matches(VK_F12, held(true, false, false)));
        assert!(Shortcut::CtrlAltB.matches(b'B' as u16, held(true, true, false)));
        assert!(!Shortcut::None.matches(VK_F12, held(false, false, false)));
    }

    #[test]
    fn a_batch_is_the_text_and_then_the_key() {
        let enter = event(VK_RETURN, 0x1C, LLKHF_EXTENDED | LLKHF_INJECTED);
        let inputs = batch(&[Out::Text("ক্ষ".into()), Out::Key], &enter);
        let seen: Vec<_> = inputs
            .iter()
            .map(|i| unsafe { i.Anonymous.ki })
            .inspect(|k| assert_eq!(k.dwExtraInfo, OWN_INPUT))
            .map(|k| (k.wVk, k.wScan, k.dwFlags))
            .collect();
        let (u, up, e) = (KEYEVENTF_UNICODE, KEYEVENTF_KEYUP, KEYEVENTF_EXTENDEDKEY);
        let unit = |c: char| [(0, c as u16, u), (0, c as u16, u | up)];
        let mut want: Vec<_> = "ক্ষ".chars().flat_map(unit).collect();
        want.extend([(VK_RETURN, 0x1C, e), (VK_RETURN, 0x1C, e | up)]);
        assert_eq!(seen, want);
    }

    #[test]
    fn a_release_pairs_with_its_press() {
        // Num Lock off changes the virtual key, not the key.
        assert_eq!(code(&event(VK_NUMPAD1, 0x4F, 0)), code(&event(VK_END, 0x4F, LLKHF_UP)));
        // The dedicated End key is another key.
        assert_ne!(code(&event(VK_NUMPAD1, 0x4F, 0)), code(&event(VK_END, 0x4F, LLKHF_EXTENDED)));
        assert_eq!(code(&event(VK_END, 0, 0)), VK_END);
    }
}
