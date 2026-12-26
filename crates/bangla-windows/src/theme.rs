//! The colours of Windows: light or dark, with the accent the user has chosen,
//! or those of a contrast theme. And what makes a window look like the others.

use crate::draw::Color;
use std::ptr::{null, null_mut};
use std::sync::OnceLock;
use windows_sys::core::{w, PCWSTR};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Graphics::Dwm::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows_sys::Win32::UI::Controls::{SetWindowTheme, MARGINS};
use windows_sys::Win32::UI::WindowsAndMessaging::{SystemParametersInfoW, SPI_GETHIGHCONTRAST};

/// Everything is opaque but `faint` and `chosen`, which lie on top of something.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Theme {
    pub dark: bool,
    /// The user needs exactly these colours, and no others.
    pub contrast: bool,
    /// Behind everything, where Windows does not put a picture of the desktop.
    pub base: Color,
    /// What the content of a window lies on.
    pub layer: Color,
    pub card: Color,
    /// Around windows, layers and cards.
    pub border: Color,
    pub input: Color,
    pub input_focused: Color,
    /// The line below a text box without the focus.
    pub input_line: Color,
    pub control: Color,
    pub control_hover: Color,
    pub control_pressed: Color,
    pub control_border: Color,
    /// The lower edge of a button, which is a little darker.
    pub control_line: Color,
    pub on_control: Color,
    pub text: Color,
    pub soft: Color,
    pub disabled: Color,
    /// Under the mouse. Contrast themes have nothing between chosen and not.
    pub faint: Color,
    pub chosen: Color,
    pub on_chosen: Color,
    pub accent: Color,
    pub accent_hover: Color,
    pub accent_pressed: Color,
    pub on_accent: Color,
    /// Small windows on top of others.
    pub popup: Color,
    pub popup_border: Color,
}

/// The shades of the accent in light and in dark windows, if Windows does not say.
const BLUE: [Color; 2] = [0xFF00_67C0, 0xFF4C_C2FF];
const WHITE: Color = 0xFFFF_FFFF;
const BLACK: Color = 0xFF00_0000;

fn with_opacity(color: Color, percent: u32) -> Color {
    color & 0xFF_FFFF | (percent * 255 / 100) << 24
}

/// `percent` of `color`, and the rest of `under`.
pub fn blend(color: Color, under: Color, percent: u32) -> Color {
    let channel = |shift: u32| {
        let (a, b) = (color >> shift & 0xFF, under >> shift & 0xFF);
        ((a * percent + b * (100 - percent) + 50) / 100) << shift
    };
    0xFF00_0000 | channel(16) | channel(8) | channel(0)
}

/// How bright it looks, as WCAG has it: 0 to 1.
fn luminance(color: Color) -> f32 {
    let channel = |shift: u32| {
        let c = (color >> shift & 0xFF) as f32 / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0)
}

fn contrast(a: Color, b: Color) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

impl Theme {
    /// What the user has set at this moment.
    pub fn now() -> Theme {
        if is_contrast() {
            return Theme::with_contrast();
        }
        let dark = !apps_are_light();
        Theme::new(dark, accent(dark))
    }

    pub fn new(dark: bool, accent: Color) -> Theme {
        let layer = if dark { 0xFF27_2727 } else { 0xFFF9_F9F9 };
        // Usually white in light windows and black in dark ones.
        let usual = if dark { BLACK } else { WHITE };
        let other = if dark { WHITE } else { BLACK };
        let on_accent = if contrast(usual, accent) >= 4.5 || contrast(usual, accent) > contrast(other, accent) {
            usual
        } else {
            other
        };
        let shared = Theme {
            dark,
            contrast: false,
            base: 0xFFF3_F3F3,
            layer,
            card: 0xFFFD_FDFD,
            border: 0xFFE5_E5E5,
            input: 0xFFFF_FFFF,
            input_focused: 0xFFFF_FFFF,
            input_line: 0xFF86_8686,
            control: 0xFFFE_FEFE,
            control_hover: 0xFFF6_F6F6,
            control_pressed: 0xFFF3_F3F3,
            control_border: 0xFFE3_E3E3,
            control_line: 0xFFCC_CCCC,
            on_control: 0xFF1A_1A1A,
            text: 0xFF1A_1A1A,
            soft: 0xFF5D_5D5D,
            disabled: 0xFF9D_9D9D,
            faint: with_opacity(BLACK, 4),
            chosen: with_opacity(BLACK, 6),
            on_chosen: 0xFF1A_1A1A,
            accent,
            accent_hover: blend(accent, layer, 90),
            accent_pressed: blend(accent, layer, 80),
            on_accent,
            popup: 0xFFF9_F9F9,
            popup_border: 0xFFD0_D0D0,
        };
        if !dark {
            return shared;
        }
        Theme {
            base: 0xFF20_2020,
            card: 0xFF2F_2F2F,
            border: 0xFF3A_3A3A,
            input: 0xFF32_3232,
            input_focused: 0xFF1E_1E1E,
            input_line: 0xFF9A_9A9A,
            control: 0xFF37_3737,
            control_hover: 0xFF3E_3E3E,
            control_pressed: 0xFF2F_2F2F,
            control_border: 0xFF45_4545,
            control_line: 0xFF45_4545,
            on_control: WHITE,
            text: WHITE,
            soft: 0xFFC8_C8C8,
            disabled: 0xFF7A_7A7A,
            faint: with_opacity(WHITE, 5),
            chosen: with_opacity(WHITE, 8),
            on_chosen: WHITE,
            popup: 0xFF2C_2C2C,
            popup_border: 0xFF45_4545,
            ..shared
        }
    }

    /// Made of the colours of the system, which a contrast theme sets.
    pub fn with_contrast() -> Theme {
        let system = system_color;
        let (window, text) = (system(COLOR_WINDOW), system(COLOR_WINDOWTEXT));
        let (chosen, on_chosen) = (system(COLOR_HIGHLIGHT), system(COLOR_HIGHLIGHTTEXT));
        let (button, on_button) = (system(COLOR_BTNFACE), system(COLOR_BTNTEXT));
        Theme {
            dark: luminance(window) < 0.2,
            contrast: true,
            base: window,
            layer: window,
            card: window,
            border: text,
            input: window,
            input_focused: window,
            input_line: text,
            control: button,
            control_hover: button,
            control_pressed: button,
            control_border: on_button,
            control_line: on_button,
            on_control: on_button,
            text,
            soft: text,
            disabled: system(COLOR_GRAYTEXT),
            faint: 0,
            chosen,
            on_chosen,
            accent: chosen,
            accent_hover: chosen,
            accent_pressed: chosen,
            on_accent: on_chosen,
            popup: window,
            popup_border: text,
        }
    }

    /// `faint` as an opaque colour: something set into `under`.
    pub fn faint_on(&self, under: Color) -> Color {
        blend(self.faint, under, (self.faint >> 24) * 100 / 255)
    }
}

pub fn system_color(index: SYS_COLOR_INDEX) -> Color {
    let [_, blue, green, red] = unsafe { GetSysColor(index) }.to_be_bytes();
    u32::from_be_bytes([0xFF, red, green, blue])
}

fn is_contrast() -> bool {
    let mut info = HIGHCONTRASTW { cbSize: size_of::<HIGHCONTRASTW>() as u32, ..Default::default() };
    let size = info.cbSize;
    let known = unsafe { SystemParametersInfoW(SPI_GETHIGHCONTRAST, size, (&raw mut info).cast(), 0) };
    known != 0 && info.dwFlags & HCF_HIGHCONTRASTON != 0
}

/// Fills as much of `data` as there is, and says how much that was.
fn setting(root: HKEY, key: PCWSTR, name: PCWSTR, kinds: u32, data: &mut [u8]) -> Option<usize> {
    let mut size = data.len() as u32;
    let failed = unsafe { RegGetValueW(root, key, name, kinds, null_mut(), data.as_mut_ptr().cast(), &mut size) };
    (failed == 0).then_some(size as usize)
}

fn apps_are_light() -> bool {
    let key = w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
    let mut light = [0; 4];
    let known = setting(HKEY_CURRENT_USER, key, w!("AppsUseLightTheme"), RRF_RT_REG_DWORD, &mut light);
    known.is_none() || light != [0; 4]
}

/// The shade that Windows uses for its own buttons.
fn accent(dark: bool) -> Color {
    let key = w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Accent");
    // Eight colours from the lightest shade to the darkest. The fourth is the
    // accent itself, the last something else.
    let mut shades = [0; 32];
    match setting(HKEY_CURRENT_USER, key, w!("AccentPalette"), RRF_RT_REG_BINARY, &mut shades) {
        Some(32) => {
            let shade = &shades[if dark { 4 } else { 16 }..];
            u32::from_be_bytes([0xFF, shade[0], shade[1], shade[2]])
        }
        _ => BLUE[dark as usize],
    }
}

/// 22000 and later is Windows 11.
fn build() -> u32 {
    static BUILD: OnceLock<u32> = OnceLock::new();
    *BUILD.get_or_init(|| {
        let key = w!(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion");
        let mut text = [0; 32];
        let n = setting(HKEY_LOCAL_MACHINE, key, w!("CurrentBuildNumber"), RRF_RT_REG_SZ, &mut text).unwrap_or(0);
        let digits = text[..n].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]]) as u8 as char);
        digits.take_while(char::is_ascii_digit).collect::<String>().parse().unwrap_or(0)
    })
}

/// Functions of Windows that have a number but no name. Without them, menus and
/// scroll bars stay light. Explorer and many programs rely on them.
struct DarkMode {
    allow_for_program: unsafe extern "system" fn(i32) -> i32,
    allow_for_window: unsafe extern "system" fn(HWND, bool) -> bool,
    refresh: unsafe extern "system" fn(),
    flush_menus: unsafe extern "system" fn(),
}

fn dark_mode() -> Option<&'static DarkMode> {
    static FOUND: OnceLock<Option<DarkMode>> = OnceLock::new();
    let find = || unsafe {
        // Before this, the numbers belonged to other functions.
        if build() < 17763 {
            return None;
        }
        let library = LoadLibraryExW(w!("uxtheme.dll"), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
        let numbered =
            |number: usize| if library.is_null() { None } else { GetProcAddress(library, number as *const u8) };
        Some(DarkMode {
            allow_for_program: std::mem::transmute::<_, unsafe extern "system" fn(i32) -> i32>(numbered(135)?),
            allow_for_window: std::mem::transmute::<_, unsafe extern "system" fn(HWND, bool) -> bool>(numbered(133)?),
            refresh: std::mem::transmute::<_, unsafe extern "system" fn()>(numbered(104)?),
            flush_menus: std::mem::transmute::<_, unsafe extern "system" fn()>(numbered(136)?),
        })
    };
    FOUND.get_or_init(find).as_ref()
}

/// Menus follow the user from now on. Call it again when the setting changes.
pub fn dark_menus() {
    if let Some(functions) = dark_mode() {
        unsafe {
            // "Allow", which is not "force".
            (functions.allow_for_program)(1);
            (functions.refresh)();
            (functions.flush_menus)();
        }
    }
}

/// Scroll bars and the like in the colours of `theme`.
pub fn dress_control(control: HWND, theme: &Theme) {
    let dark = theme.dark && !theme.contrast;
    let name = if dark { w!("DarkMode_Explorer") } else { w!("Explorer") };
    unsafe {
        if let Some(functions) = dark_mode() {
            (functions.allow_for_window)(control, dark);
        }
        SetWindowTheme(control, name, null());
    }
}

pub fn set_attribute(window: HWND, attribute: DWMWINDOWATTRIBUTE, value: u32) -> bool {
    unsafe { DwmSetWindowAttribute(window, attribute as u32, (&raw const value).cast(), 4) >= 0 }
}

/// Whether a WM_SETTINGCHANGE is about light and dark. There are many others.
///
/// # Safety
/// `lparam` must be that of the message.
pub unsafe fn is_about_colors(lparam: isize) -> bool {
    let name = lparam as *const u16;
    !name.is_null() && "ImmersiveColorSet\0".encode_utf16().enumerate().all(|(i, unit)| *name.add(i) == unit)
}

/// Windows writes them the other way round.
pub fn colorref(color: Color) -> u32 {
    let [_, red, green, blue] = color.to_be_bytes();
    u32::from_be_bytes([0, blue, green, red])
}

/// Dress the frame of a window. True if the first `left` pixels of its inside
/// belong to the frame from now on: Windows shows Mica there, wherever the window
/// itself paints nothing.
pub fn dress_window(window: HWND, theme: &Theme, left: i32) -> bool {
    let dark = (theme.dark && !theme.contrast) as u32;
    if !set_attribute(window, DWMWA_USE_IMMERSIVE_DARK_MODE, dark) && build() >= 17763 {
        // Its number before version 2004 of Windows 10.
        set_attribute(window, 19, dark);
    }
    let kind = if theme.contrast { DWMSBT_NONE } else { DWMSBT_MAINWINDOW };
    // Windows 11 has this since its version 22H2.
    let mica = build() >= 22621 && set_attribute(window, DWMWA_SYSTEMBACKDROP_TYPE, kind as u32) && !theme.contrast;
    let margins = MARGINS { cxLeftWidth: if mica { left } else { 0 }, ..Default::default() };
    let extended = unsafe { DwmExtendFrameIntoClientArea(window, &margins) } >= 0;
    if !mica && build() >= 22000 {
        // The title bar goes with the rest at least.
        const DEFAULT: u32 = 0xFFFF_FFFF;
        set_attribute(window, DWMWA_CAPTION_COLOR, if theme.contrast { DEFAULT } else { colorref(theme.base) });
    }
    mica && extended
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_can_be_read() {
        // The shades Windows makes of its blue, and difficult ones.
        let accents = [0xFF00_67C0, 0xFF4C_C2FF, 0xFFFF_EB3B, 0xFF10_1010, 0xFF88_8888, 0xFFE8_1123];
        for dark in [false, true] {
            for accent in accents {
                let t = Theme::new(dark, accent);
                for under in [t.base, t.layer, t.card, t.input, t.input_focused, t.control, t.control_hover, t.popup] {
                    assert!(contrast(t.text, under) > 10.0, "{under:x}");
                    assert!(contrast(t.soft, under) > 4.5, "{under:x}");
                    assert!(contrast(t.disabled, under) > 2.0, "{under:x}");
                }
                assert!(contrast(t.on_accent, t.accent) >= 4.5, "on {accent:x}");
            }
        }
    }

    #[test]
    fn follows_the_settings() {
        assert!(build() >= 10240, "{}", build());
        let now = Theme::now();
        assert!(now.contrast || now == Theme::new(!apps_are_light(), accent(!apps_are_light())));
        assert_eq!(colorref(0xFF11_2233), 0x33_2211);
    }
}
