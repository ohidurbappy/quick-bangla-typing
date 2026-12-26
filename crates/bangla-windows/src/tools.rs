//! The window with the tools for finished text: Bijoy, Banglish, wrong
//! characters, numbers and dates.
//!
//! It has a thread of its own, so that `popup` can ask it for its caret like any
//! other program, and a long text does not keep the tray icon waiting. What
//! needs the language model is done on yet another thread (`work`).

mod flaws;
mod layout;
mod look;
#[cfg(test)]
mod tests;
mod work;

use self::flaws::{Key, Row};
use self::look::Frame;
use self::work::{Done, Job, Worker};
use crate::clipboard::{self, Problem};
use crate::theme::{self, Theme};
use crate::tray::{self, wide};
use bangla_core::bijoy::{self, Fonts};
use bangla_core::calendar;
use bangla_core::clean::Edit;
use bangla_core::numbers::{self, Lakh, Number};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::ptr::{null, null_mut};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use windows_sys::core::{w, PCWSTR};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, SYSTEMTIME, WPARAM};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::SystemInformation::GetLocalTime;
use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// The controls. Those of a page share the hundreds.
mod id {
    /// The list of pages.
    pub const NAV: i32 = 10;

    pub const TO_UNICODE: i32 = 100;
    pub const TO_BIJOY: i32 = 101;
    pub const NEWER: i32 = 102;
    pub const OLDER: i32 = 103;
    pub const FONTS_NOTE: i32 = 104;
    pub const BIJOY_LABEL: i32 = 105;
    pub const BIJOY_IN: i32 = 106;
    pub const BIJOY_OUT_LABEL: i32 = 107;
    pub const BIJOY_OUT: i32 = 108;
    pub const BIJOY_NOTE: i32 = 109;
    pub const BIJOY_SAID: i32 = 110;
    pub const BIJOY_COPY: i32 = 111;
    pub const BIJOY_SWAP: i32 = 112;
    pub const BIJOY_CLEAR: i32 = 113;

    pub const BANGLISH_LABEL: i32 = 200;
    pub const BANGLISH_IN: i32 = 201;
    pub const BANGLISH_OUT_LABEL: i32 = 202;
    pub const BANGLISH_OUT: i32 = 203;
    pub const BANGLISH_NOTE: i32 = 204;
    pub const BANGLISH_SAID: i32 = 205;
    pub const BANGLISH_COPY: i32 = 206;
    pub const BANGLISH_CLEAR: i32 = 207;

    pub const FIX_LABEL: i32 = 300;
    pub const FIX_TEXT: i32 = 301;
    pub const FIX_NOTE: i32 = 302;
    pub const FIX_LIST: i32 = 303;
    pub const FIX_SAID: i32 = 304;
    pub const FIX_APPLY: i32 = 305;
    pub const FIX_COPY: i32 = 306;
    pub const FIX_CLEAR: i32 = 307;

    pub const NUMBER_LABEL: i32 = 400;
    pub const NUMBER: i32 = 401;
    pub const NUMBER_NOTE: i32 = 402;
    pub const LOKKHO: i32 = 404;
    pub const LAKH: i32 = 405;
    /// Of the first result: its label, its text, its button, and so on.
    pub const NUMBER_RESULTS: i32 = 410;
    pub const CHEQUE_NOTE: i32 = 430;
    pub const DIGITS_LABEL: i32 = 431;
    pub const DIGITS: i32 = 432;
    pub const NUMBERS_SAID: i32 = 433;
    pub const DIGITS_BANGLA: i32 = 434;
    pub const DIGITS_ENGLISH: i32 = 435;
    pub const DIGITS_COPY: i32 = 436;

    pub const DATE_LABEL: i32 = 500;
    pub const DATE: i32 = 501;
    pub const TODAY: i32 = 502;
    pub const DATE_RESULTS: i32 = 510;
    pub const DATE_NOTE: i32 = 530;
    pub const CALENDAR_NOTE: i32 = 531;
    pub const DATE_SAID: i32 = 532;
}

const PAGES: [&str; 5] = ["Bijoy", "Banglish", "Fix text", "Numbers", "Date"];
const HEADINGS: [&str; 5] = ["Bijoy and Unicode", "Banglish to Bangla", "Fix Bangla text", "Numbers", "Date"];
const FIX_PAGE: usize = 2;
/// Where typing starts on each page, and where it reports what it did.
const FIRST: [i32; 5] = [id::BIJOY_IN, id::BANGLISH_IN, id::FIX_TEXT, id::NUMBER, id::DATE];
const SAID: [i32; 5] = [id::BIJOY_SAID, id::BANGLISH_SAID, id::FIX_SAID, id::NUMBERS_SAID, id::DATE_SAID];
const NUMBER_RESULTS: [&str; 4] = ["Bangla digits", "English digits", "In words", "Taka in words"];
const DATE_RESULTS: [&str; 4] = ["Bangla date", "Gregorian date", "Day of the week", "Both dates"];

/// Of the list of changes: what the user should look at, and the columns.
const GROUPS: [&str; 2] = ["Certain", "For you to decide"];
const COLUMNS: [&str; 5] = ["Found", "Change to", "Reason", "Where", "Times"];

const BIJOY_INPUT: &str = "Bijoy &text, such as Avgvi †mvbvi evsjv";
const UNICODE_INPUT: &str = "Unicode &text";

const BUSY: &str = "Not copied: another program is using the clipboard. Try again in a moment.";

/// The most a text box takes, in UTF-16 units. Windows gets slow with more.
const LONGEST: usize = 1_000_000;
/// From this length on, wait for a pause in the typing.
const LONG: usize = 20_000;
/// The rows of the list of changes. The rest follows when these are done.
const MOST_ROWS: usize = 1000;

// Timers: a text waits for a pause in the typing.
const BIJOY_WAITS: usize = 1;
const BANGLISH_WAITS: usize = 2;
const FIX_WAITS: usize = 3;
/// Looks whether it is another day.
const DAY: usize = 4;

/// The worker has something in `done`.
const WORK_DONE: u32 = WM_APP + 1;

/// Marks the text boxes that the keyboard types Bangla into (`GWLP_USERDATA`).
const TAKES_BANGLA: isize = 0x424B_4259;

static OPEN: AtomicBool = AtomicBool::new(false);
static WINDOW: AtomicIsize = AtomicIsize::new(0);
/// The page to begin with: the one last seen.
static PAGE: AtomicIsize = AtomicIsize::new(0);

thread_local! {
    static UI: RefCell<Option<Rc<Ui>>> = const { RefCell::new(None) };
}

/// Show the window. There is one at most. `learned` gives the words learned so
/// far, and is called on another thread.
pub fn open(learned: impl Fn() -> String + Send + 'static) {
    if OPEN.swap(true, Ordering::SeqCst) {
        let window = WINDOW.load(Ordering::SeqCst) as HWND;
        unsafe {
            if IsIconic(window) != 0 {
                ShowWindowAsync(window, SW_RESTORE);
            }
            SetForegroundWindow(window);
        }
        return;
    }
    std::thread::spawn(move || {
        unsafe { CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) };
        match Ui::create(learned) {
            Some(ui) => {
                WINDOW.store(ui.window as isize, Ordering::SeqCst);
                unsafe {
                    ShowWindow(ui.window, SW_SHOWNORMAL);
                    SetForegroundWindow(ui.window);
                }
                let mut msg = MSG::default();
                while unsafe { GetMessageW(&mut msg, null_mut(), 0, 0) } > 0 {
                    ui.dispatch(&msg);
                }
            }
            None => tray::error("Windows did not open the window for the tools."),
        }
        WINDOW.store(0, Ordering::SeqCst);
        OPEN.store(false, Ordering::SeqCst);
    });
}

/// Whether the keyboard may type Bangla into this control of our own. Quick, and
/// safe from any thread.
pub fn takes_bangla(control: HWND) -> bool {
    unsafe { GetWindowLongPtrW(control, GWLP_USERDATA) == TAKES_BANGLA }
}

/// Never borrowed while Windows is called: its controls answer with messages
/// that need the state.
struct Ui {
    window: HWND,
    /// In the order of the Tab key.
    controls: Vec<(i32, HWND)>,
    page: Cell<usize>,
    dpi: Cell<i32>,
    /// How large the user wants texts to be, in percent. Everything follows.
    scale: Cell<i32>,
    fonts: Cell<UiFonts>,
    /// Buttons with nothing to do. What is hidden is disabled as well, or else
    /// its access key would still work.
    idle: RefCell<HashSet<i32>>,
    /// Had the focus when another window took it.
    focus: Cell<HWND>,
    worker: Worker,
    /// The text that was searched, and what was found.
    found: RefCell<(String, Vec<Row>)>,
    /// What the user ticked or did not, for when the list is made anew.
    decided: RefCell<HashMap<Key, bool>>,
    /// The list is being made, and its messages are not from the user.
    filling: Cell<bool>,
    /// A text is on its way into a text box, which is empty for a moment.
    replacing: Cell<bool>,
    /// The text box that did not take all of what was pasted.
    cut: Cell<i32>,
    /// Follow the calendar until another day is chosen.
    is_today: Cell<bool>,

    // How it looks (`look`) and where that is (`layout`).
    /// Names for what shows only a picture.
    tips: HWND,
    theme: Cell<Theme>,
    /// Windows paints the background of the list of pages.
    see_through: Cell<bool>,
    /// The width of the list of pages with its margins.
    pane: Cell<i32>,
    /// The page under the mouse.
    hot: Cell<Option<usize>>,
    heading: Cell<Option<RECT>>,
    frames: RefCell<Vec<Frame>>,
}

#[derive(Clone, Copy)]
struct UiFonts {
    plain: HFONT,
    /// `plain` for places where the background may be anything.
    smooth: HFONT,
    strong: HFONT,
    title: HFONT,
    icons: HFONT,
    small_icons: HFONT,
    /// For Bangla, and larger.
    text: HFONT,
    /// For Bijoy, if the computer has such a font.
    bijoy: HFONT,
}

impl UiFonts {
    fn delete(self) {
        let UiFonts { plain, smooth, strong, title, icons, small_icons, text, bijoy } = self;
        for font in [plain, smooth, strong, title, icons, small_icons, text, bijoy] {
            unsafe { DeleteObject(font) };
        }
    }
}

impl Ui {
    fn create(learned: impl Fn() -> String + Send + 'static) -> Option<Rc<Ui>> {
        let class = w!("BanglaKeyboardTools");
        let window = unsafe {
            let controls = INITCOMMONCONTROLSEX {
                dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
                dwICC: ICC_STANDARD_CLASSES | ICC_BAR_CLASSES | ICC_LISTVIEW_CLASSES | ICC_DATE_CLASSES,
            };
            InitCommonControlsEx(&controls);
            let instance = GetModuleHandleW(null());
            let icon = |width, height| {
                let size = (GetSystemMetrics(width), GetSystemMetrics(height));
                LoadImageW(instance, 1 as PCWSTR, IMAGE_ICON, size.0, size.1, LR_SHARED)
            };
            let info = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(on_message),
                hInstance: instance,
                hIcon: icon(SM_CXICON, SM_CYICON),
                hIconSm: icon(SM_CXSMICON, SM_CYSMICON),
                hCursor: LoadCursorW(null_mut(), IDC_ARROW),
                lpszClassName: class,
                ..Default::default()
            };
            // Fails when it is opened again, because the class is still there.
            RegisterClassExW(&info);
            let style = WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN;
            let (at, title) = (CW_USEDEFAULT, w!("Bangla tools"));
            CreateWindowExW(0, class, title, style, at, at, at, at, null_mut(), null_mut(), instance, null())
        };
        if window.is_null() {
            return None;
        }
        let handle = window as isize;
        let wake = move || unsafe {
            PostMessageW(handle as HWND, WORK_DONE, 0, 0);
        };
        let dpi = unsafe { GetDpiForWindow(window) } as i32;
        let scale = layout::text_scale(window, dpi);
        let page = PAGE.load(Ordering::SeqCst) as usize;
        let ui = Rc::new(Ui {
            window,
            controls: layout::controls(window),
            page: Cell::new(page),
            dpi: Cell::new(dpi),
            scale: Cell::new(scale),
            fonts: Cell::new(layout::fonts(dpi, scale)),
            idle: RefCell::default(),
            focus: Cell::new(null_mut()),
            worker: Worker::start(learned, wake),
            found: RefCell::default(),
            decided: RefCell::default(),
            filling: Cell::new(false),
            replacing: Cell::new(false),
            cut: Cell::new(0),
            is_today: Cell::new(true),
            tips: layout::tips(window),
            theme: Cell::new(Theme::now()),
            see_through: Cell::new(false),
            pane: Cell::new(0),
            hot: Cell::new(None),
            heading: Cell::new(None),
            frames: RefCell::default(),
        });
        UI.set(Some(ui.clone()));
        ui.prepare(page);
        Some(ui)
    }

    fn prepare(&self, page: usize) {
        self.give_fonts();
        for name in PAGES {
            self.send(id::NAV, LB_ADDSTRING, 0, wide(name).as_ptr() as LPARAM);
        }
        self.send(id::NAV, LB_SETCURSEL, page, 0);
        for box_ in [id::BIJOY_IN, id::BANGLISH_IN, id::FIX_TEXT, id::DIGITS, id::NUMBER] {
            self.send(box_, EM_SETLIMITTEXT, LONGEST, 0);
        }
        // Texts from other systems end their lines in other ways.
        const ANY_LINE_END: usize = (ES_EX_ALLOWEOL_CR | ES_EX_ALLOWEOL_LF | ES_EX_CONVERT_EOL_ON_PASTE) as usize;
        for box_ in [id::BIJOY_IN, id::BANGLISH_IN, id::FIX_TEXT, id::DIGITS] {
            self.send(box_, EM_SETEXTENDEDSTYLE, ANY_LINE_END, ANY_LINE_END as LPARAM);
        }
        for box_ in [id::FIX_TEXT, id::DIGITS] {
            self.take_bangla(box_, true);
        }
        for &(_, control) in self.controls.iter().filter(|c| layout::class_of(c.1) == "edit") {
            unsafe { SendMessageW(control, EM_SETWORDBREAKPROC, 0, layout::word_break as *const () as LPARAM) };
        }
        self.prepare_list();
        self.space_rows();
        for (first, chosen) in [(id::TO_UNICODE, 0), (id::NEWER, 0), (id::LOKKHO, 0)] {
            self.send(first + chosen, BM_SETCHECK, BST_CHECKED as usize, 0);
        }
        unsafe { SetTimer(self.window, DAY, 30_000, None) };

        self.direction_changed();
        self.show_banglish("", "");
        self.show_flaws(String::new(), Vec::new());
        self.convert_number();
        self.idle_digits();
        self.show_date();
        layout::first_size(self);
        self.lay_out();
        self.dress();
        self.focus.set(self.control(FIRST[page]));
    }

    // ---- controls ----

    fn control(&self, id: i32) -> HWND {
        self.controls.iter().find(|c| c.0 == id).map_or(null_mut(), |c| c.1)
    }

    fn send(&self, id: i32, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        unsafe { SendMessageW(self.control(id), message, wparam, lparam) }
    }

    fn text(&self, id: i32) -> String {
        let control = self.control(id);
        unsafe {
            let mut units = vec![0u16; GetWindowTextLengthW(control) as usize + 1];
            let n = GetWindowTextW(control, units.as_mut_ptr(), units.len() as i32);
            String::from_utf16_lossy(&units[..n as usize])
        }
    }

    fn length(&self, id: i32) -> usize {
        unsafe { GetWindowTextLengthW(self.control(id)) as usize }
    }

    /// Leaves alone what is there already, and with it the place it is scrolled to.
    fn set_text(&self, id: i32, text: &str) -> bool {
        let changed = self.length(id) != text.encode_utf16().count() || self.text(id) != text;
        if changed {
            let set = || unsafe {
                SetWindowTextW(self.control(id), wide(text).as_ptr());
            };
            // Text boxes with several lines do not report this change.
            if layout::is_long_text(id) {
                self.change_long_text(id, text.len() > LONG, set);
            } else {
                set();
            }
        }
        changed
    }

    /// Change part of a text box, in UTF-16 units, as one step to undo.
    fn replace(&self, id: i32, start: usize, end: isize, text: &str) {
        self.send(id, EM_SETSEL, start, end);
        // The limit is for what the user pastes, not for a result that got longer.
        self.send(id, EM_SETLIMITTEXT, LONGEST.max(self.length(id) + text.len()), 0);
        let replace = || {
            self.send(id, EM_REPLACESEL, 1, wide(text).as_ptr() as LPARAM);
        };
        if layout::is_long_text(id) {
            self.change_long_text(id, text.len() > LONG, replace);
        } else {
            replace();
        }
        self.send(id, EM_SETLIMITTEXT, LONGEST, 0);
    }

    /// Set a line that takes space only while there is something in it.
    fn say(&self, id: i32, text: &str) {
        if self.set_text(id, text) {
            self.lay_out();
        }
    }

    fn is_checked(&self, id: i32) -> bool {
        self.send(id, BM_GETCHECK, 0, 0) == BST_CHECKED as LRESULT
    }

    fn enable(&self, id: i32, on: bool) {
        let changed = if on { self.idle.borrow_mut().remove(&id) } else { self.idle.borrow_mut().insert(id) };
        let control = self.control(id);
        if !changed || !is_shown(control) {
            return;
        }
        // A disabled control would keep the focus, and the keys would go nowhere.
        if !on && unsafe { GetFocus() } == control {
            self.focus_on(FIRST[self.page.get()]);
        }
        unsafe { EnableWindow(control, on as i32) };
    }

    fn focus_on(&self, id: i32) {
        let control = self.control(id);
        self.focus.set(control);
        unsafe {
            // Not from another program.
            if GetActiveWindow() == self.window {
                SetFocus(control);
            }
        }
    }

    fn take_bangla(&self, id: i32, takes: bool) {
        unsafe { SetWindowLongPtrW(self.control(id), GWLP_USERDATA, if takes { TAKES_BANGLA } else { 0 }) };
    }

    fn wait(&self, timer: usize, ms: u32) {
        unsafe { SetTimer(self.window, timer, ms, None) };
    }

    fn stop_waiting(&self, timer: usize) {
        unsafe { KillTimer(self.window, timer) };
    }

    // ---- keys and pages ----

    fn dispatch(&self, msg: &MSG) {
        unsafe {
            if !(msg.message == WM_KEYDOWN && self.shortcut(msg)) && IsDialogMessageW(self.window, msg) == 0 {
                TranslateMessage(msg);
                DispatchMessageW(msg);
            }
            // When the window is minimised it is too late to ask.
            let focus = GetFocus();
            if IsChild(self.window, focus) != 0 {
                self.focus.set(focus);
            }
        }
    }

    /// Keys that work in the whole window. True if this was one.
    fn shortcut(&self, msg: &MSG) -> bool {
        let down = |key| unsafe { GetKeyState(key as i32) < 0 };
        let ctrl = down(VK_CONTROL) && !down(VK_MENU);
        let class = layout::class_of(msg.hwnd);
        match msg.wParam as VIRTUAL_KEY {
            // A text box in a dialog would close the window.
            VK_ESCAPE => class == "edit",
            VK_SPACE if !ctrl && class == "syslistview32" => {
                self.tick_selected();
                true
            }
            VK_TAB if ctrl => {
                let step = if down(VK_SHIFT) { PAGES.len() - 1 } else { 1 };
                self.show_page((self.page.get() + step) % PAGES.len());
                self.focus_on(FIRST[self.page.get()]);
                true
            }
            VK_A if ctrl && class == "edit" => {
                unsafe { SendMessageW(msg.hwnd, EM_SETSEL, 0, -1) };
                true
            }
            VK_A if ctrl && class == "syslistview32" => {
                let all = LVITEMW { stateMask: LVIS_SELECTED, state: LVIS_SELECTED, ..Default::default() };
                self.send(id::FIX_LIST, LVM_SETITEMSTATE, usize::MAX, &raw const all as LPARAM);
                true
            }
            _ => false,
        }
    }

    fn show_page(&self, page: usize) {
        self.page.set(page);
        PAGE.store(page as isize, Ordering::SeqCst);
        self.send(id::NAV, LB_SETCURSEL, page, 0);
        // Whoever goes through the list with the arrow keys stays there.
        if unsafe { GetFocus() } != self.control(id::NAV) {
            self.focus_on(id::NAV);
            self.lay_out();
            self.focus_on(FIRST[page]);
        } else {
            self.lay_out();
        }
    }

    fn copy(&self, text: &str, copied: &str) {
        let said = match clipboard::write(text) {
            Ok(()) => copied,
            Err(Problem::Busy) => BUSY,
            Err(_) => "Not copied: Windows did not take the text.",
        };
        self.say(SAID[self.page.get()], said);
    }

    /// The text in this box was changed.
    fn begin(&self, box_: i32) {
        if self.cut.get() == box_ && self.length(box_) < LONGEST {
            self.cut.set(0);
        }
        let said = if self.cut.get() == box_ {
            "This is as much as fits here. Anything beyond 1,000,000 characters was cut off."
        } else {
            ""
        };
        self.say(SAID[box_ as usize / 100 - 1], said);
    }

    fn clear(&self, box_: i32) {
        self.replace(box_, 0, -1, "");
        self.focus_on(box_);
    }

    // ---- Bijoy ----

    fn direction_changed(&self) {
        let to_bijoy = self.is_checked(id::TO_BIJOY);
        self.set_text(id::BIJOY_LABEL, if to_bijoy { UNICODE_INPUT } else { BIJOY_INPUT });
        self.take_bangla(id::BIJOY_IN, to_bijoy);
        let fonts = self.fonts.get();
        let font = if to_bijoy { fonts.bijoy } else { fonts.text };
        self.send(id::BIJOY_OUT, WM_SETFONT, font as WPARAM, 1);
        self.begin(id::BIJOY_IN);
        self.convert_bijoy();
        self.lay_out();
    }

    fn convert_bijoy(&self) {
        self.stop_waiting(BIJOY_WAITS);
        let text = self.text(id::BIJOY_IN);
        let to_bijoy = self.is_checked(id::TO_BIJOY);
        let older = self.is_checked(id::OLDER);
        let converted = match (to_bijoy, older) {
            (false, _) => bijoy::to_unicode(&text),
            // It may be Bijoy already.
            (true, _) if !bijoy::has_bangla(&text) => bijoy::Converted { text: text.clone(), unknown: Vec::new() },
            (true, false) => bijoy::from_unicode(&text, Fonts::Newer),
            (true, true) => bijoy::from_unicode(&text, Fonts::Older),
        };
        self.set_text(id::BIJOY_OUT, &converted.text);
        self.say(id::BIJOY_NOTE, &bijoy_note(&text, to_bijoy, converted.text != text, &converted.unknown));
        self.enable(id::BIJOY_COPY, !text.is_empty());
        self.enable(id::BIJOY_SWAP, !text.is_empty());
        self.enable(id::BIJOY_CLEAR, !text.is_empty());
    }

    /// Go on with the result, in the other direction.
    fn swap(&self) {
        self.convert_bijoy();
        let result = self.text(id::BIJOY_OUT);
        let to_bijoy = self.is_checked(id::TO_BIJOY);
        for (radio, on) in [(id::TO_UNICODE, to_bijoy), (id::TO_BIJOY, !to_bijoy)] {
            self.send(radio, BM_SETCHECK, on as usize, 0);
        }
        self.replace(id::BIJOY_IN, 0, -1, &result);
        self.direction_changed();
    }

    // ---- Banglish ----

    fn banglish_changed(&self) {
        self.begin(id::BANGLISH_IN);
        self.enable(id::BANGLISH_COPY, false);
        self.enable(id::BANGLISH_CLEAR, self.length(id::BANGLISH_IN) > 0);
        self.wait(BANGLISH_WAITS, if self.length(id::BANGLISH_IN) < LONG { 150 } else { 600 });
    }

    fn show_banglish(&self, from: &str, to: &str) {
        self.set_text(id::BANGLISH_OUT, to);
        let note = if from.trim().is_empty() {
            "English words are written in Bangla letters too. Web addresses, e-mail addresses and abbreviations in \
             capitals stay as they are."
        } else if from == to {
            "There is nothing to convert: no Bangla in English letters was found."
        } else {
            "Read it through: some words can be meant in several ways."
        };
        self.say(id::BANGLISH_NOTE, note);
        self.enable(id::BANGLISH_COPY, !from.is_empty());
        self.enable(id::BANGLISH_CLEAR, !from.is_empty());
    }

    /// The worker has something to show.
    fn receive(&self) {
        // Only the last word on the progress is worth showing.
        let mut progress = None;
        while let Ok(done) = self.worker.done.try_recv() {
            match done {
                Done::Progress(percent) => progress = Some(percent),
                // Others are out of date, and there will be a new one.
                Done::Banglish { from, to } => {
                    progress = None;
                    if from == self.text(id::BANGLISH_IN) {
                        self.show_banglish(&from, &to);
                    }
                }
                Done::Flaws { text, rows } => {
                    if text == self.text(id::FIX_TEXT) {
                        self.show_flaws(text, rows);
                    }
                }
            }
        }
        if let Some(percent) = progress {
            self.say(id::BANGLISH_NOTE, &format!("Converting\u{2026} {percent} %"));
        }
    }

    // ---- wrong characters ----

    fn prepare_list(&self) {
        let style = LVS_EX_CHECKBOXES | LVS_EX_FULLROWSELECT | LVS_EX_DOUBLEBUFFER | LVS_EX_LABELTIP;
        self.send(id::FIX_LIST, LVM_SETEXTENDEDLISTVIEWSTYLE, 0, style as LPARAM);
        for (i, name) in COLUMNS.into_iter().enumerate() {
            let name = wide(name);
            let format = if i == 4 { LVCFMT_RIGHT } else { LVCFMT_LEFT };
            let column = LVCOLUMNW {
                mask: LVCF_TEXT | LVCF_FMT,
                fmt: format,
                pszText: name.as_ptr().cast_mut(),
                ..Default::default()
            };
            self.send(id::FIX_LIST, LVM_INSERTCOLUMNW, i, &raw const column as LPARAM);
        }
        self.send(id::FIX_LIST, LVM_ENABLEGROUPVIEW, 1, 0);
        for (group, name) in (0..).zip(GROUPS) {
            let name = wide(name);
            let group = LVGROUP {
                cbSize: size_of::<LVGROUP>() as u32,
                mask: LVGF_HEADER | LVGF_GROUPID,
                pszHeader: name.as_ptr().cast_mut(),
                iGroupId: group,
                ..Default::default()
            };
            self.send(id::FIX_LIST, LVM_INSERTGROUP, usize::MAX, &raw const group as LPARAM);
        }
    }

    fn fix_changed(&self) {
        self.begin(id::FIX_TEXT);
        self.enable(id::FIX_APPLY, false);
        let empty = self.length(id::FIX_TEXT) == 0;
        self.enable(id::FIX_COPY, !empty);
        self.enable(id::FIX_CLEAR, !empty);
        if empty {
            self.decided.borrow_mut().clear();
        }
        self.wait(FIX_WAITS, if self.length(id::FIX_TEXT) < LONG { 200 } else { 600 });
    }

    fn show_flaws(&self, text: String, rows: Vec<Row>) {
        let empty = text.trim().is_empty();
        let shown: Vec<(Row, bool)> = {
            let decided = self.decided.borrow();
            let ticked = |r: &Row| decided.get(&r.key).copied().unwrap_or(r.key.sure);
            rows.iter().take(MOST_ROWS).map(|r| (r.clone(), ticked(r))).collect()
        };
        let note = match rows.len() {
            0 if empty => "This finds wrong characters, not spelling mistakes.".to_string(),
            0 => "No wrong characters found. The spelling was not checked.".to_string(),
            n if n > MOST_ROWS => {
                format!(
                    "Tick what to change. These are the first {MOST_ROWS} of {n} kinds; the others follow after them."
                )
            }
            _ => "Tick what to change.".to_string(),
        };
        *self.found.borrow_mut() = (text, rows);

        self.filling.set(true);
        self.send(id::FIX_LIST, WM_SETREDRAW, 0, 0);
        self.send(id::FIX_LIST, LVM_DELETEALLITEMS, 0, 0);
        for (i, (row, ticked)) in shown.iter().enumerate() {
            let Key { sure, why, from, to } = &row.key;
            let times = format!("{}", row.edits.len());
            let cells = [from, to, flaws::reason(*why), &row.example, &times];
            for (column, cell) in cells.into_iter().enumerate() {
                let cell = wide(cell);
                let mut item = LVITEMW {
                    mask: LVIF_TEXT,
                    iItem: i as i32,
                    iSubItem: column as i32,
                    pszText: cell.as_ptr().cast_mut(),
                    ..Default::default()
                };
                let message = if column == 0 {
                    item.mask |= LVIF_GROUPID;
                    item.iGroupId = !sure as i32;
                    LVM_INSERTITEMW
                } else {
                    LVM_SETITEMW
                };
                self.send(id::FIX_LIST, message, 0, &raw const item as LPARAM);
            }
            self.tick(i, *ticked);
        }
        // Where the keys begin.
        let first = LVITEMW { stateMask: LVIS_FOCUSED, state: LVIS_FOCUSED, ..Default::default() };
        self.send(id::FIX_LIST, LVM_SETITEMSTATE, 0, &raw const first as LPARAM);
        self.send(id::FIX_LIST, WM_SETREDRAW, 1, 0);
        unsafe { InvalidateRect(self.control(id::FIX_LIST), null(), 1) };
        self.filling.set(false);
        self.say(id::FIX_NOTE, &note);
        self.count_chosen();
        // The list may have a scroll bar now, or none any more.
        if self.page.get() == FIX_PAGE {
            self.fit_columns();
        }
        for button in [id::FIX_COPY, id::FIX_CLEAR] {
            self.enable(button, self.length(id::FIX_TEXT) > 0);
        }
    }

    /// The picture beside a row is 1 for an empty box and 2 for a ticked one.
    fn tick(&self, row: usize, on: bool) {
        let state = (1 + on as u32) << 12;
        let item = LVITEMW { stateMask: LVIS_STATEIMAGEMASK, state, ..Default::default() };
        self.send(id::FIX_LIST, LVM_SETITEMSTATE, row, &raw const item as LPARAM);
    }

    fn is_ticked(&self, row: usize) -> bool {
        self.send(id::FIX_LIST, LVM_GETITEMSTATE, row, LVIS_STATEIMAGEMASK as LPARAM) >> 12 == 2
    }

    fn ticked(&self, row: usize) {
        let on = self.is_ticked(row);
        if let Some(row) = self.found.borrow().1.get(row) {
            self.decided.borrow_mut().insert(row.key.clone(), on);
        }
        self.count_chosen();
    }

    /// The Space key in the list: every selected row follows the one with the focus.
    fn tick_selected(&self) {
        let next = |after: usize, which: u32| self.send(id::FIX_LIST, LVM_GETNEXTITEM, after, which as LPARAM);
        let Ok(focused) = usize::try_from(next(usize::MAX, LVNI_FOCUSED)) else { return };
        let on = !self.is_ticked(focused);
        let mut rows = vec![focused];
        let mut at = usize::MAX;
        while let Ok(row) = usize::try_from(next(at, LVNI_SELECTED)) {
            rows.push(row);
            at = row;
        }
        if !rows[1..].contains(&focused) {
            rows.truncate(1);
        }
        self.filling.set(true);
        for &row in &rows {
            self.tick(row, on);
        }
        self.filling.set(false);
        let found = self.found.borrow();
        self.decided.borrow_mut().extend(rows.iter().filter_map(|&r| found.1.get(r)).map(|r| (r.key.clone(), on)));
        drop(found);
        self.count_chosen();
    }

    fn chosen(&self) -> Vec<Edit> {
        let rows = self.send(id::FIX_LIST, LVM_GETITEMCOUNT, 0, 0) as usize;
        let ticked: Vec<bool> = (0..rows).map(|i| self.is_ticked(i)).collect();
        let found = self.found.borrow();
        found.1.iter().zip(ticked).filter(|(_, on)| *on).flat_map(|(row, _)| row.edits.clone()).collect()
    }

    fn count_chosen(&self) {
        let n = self.chosen().len();
        let label = match n {
            0 => "&Make changes".to_string(),
            1 => "&Make 1 change".to_string(),
            n => format!("&Make {n} changes"),
        };
        if self.set_text(id::FIX_APPLY, &label) {
            self.lay_out();
        }
        // Not while a new search is due.
        self.enable(id::FIX_APPLY, n > 0 && self.found.borrow().0 == self.text(id::FIX_TEXT));
    }

    fn fix(&self) {
        let edits = self.chosen();
        let n = edits.len();
        let text = self.text(id::FIX_TEXT);
        let change = {
            let found = self.found.borrow();
            if found.0 == text {
                flaws::join(&text, edits.clone())
            } else {
                None
            }
        };
        let Some(change) = change else { return };
        let top = self.send(id::FIX_TEXT, EM_GETFIRSTVISIBLELINE, 0, 0);
        // The box is empty for a moment, which would clear this.
        let mut decided = self.decided.borrow().clone();
        self.replace(id::FIX_TEXT, change.start, change.end as isize, &change.to);
        let declined: Vec<Row> =
            self.found.borrow().1.iter().filter(|r| decided.get(&r.key) == Some(&false)).cloned().collect();
        decided.extend(flaws::carry(&declined, edits, &self.text(id::FIX_TEXT)).into_iter().map(|key| (key, false)));
        *self.decided.borrow_mut() = decided;
        let now = self.send(id::FIX_TEXT, EM_GETFIRSTVISIBLELINE, 0, 0);
        self.send(id::FIX_TEXT, EM_LINESCROLL, 0, top - now);
        let made = if n == 1 { "1 change made.".to_string() } else { format!("{n} changes made.") };
        self.say(id::FIX_SAID, &format!("{made} Ctrl+Z in the text takes them back."));
    }

    // ---- numbers ----

    fn convert_number(&self) {
        let text = self.text(id::NUMBER);
        let lakh = if self.is_checked(id::LAKH) { Lakh::Lakh } else { Lakh::Lokkho };
        let number = Number::parse(&text);
        let note = if text.trim().is_empty() || number.is_some() {
            "Bangla or English digits, with or without commas: 12,34,567.50"
        } else {
            "This is not clearly one number."
        };
        let results = number.map_or([const { Err("") }; 4], |n| {
            let grouped = n.grouped();
            let words = n.words(lakh).ok_or("Too large for words");
            let taka = n.taka(lakh).ok_or(if words.is_ok() { "Not an amount of money" } else { "Too large for words" });
            [Ok(numbers::bangla_digits(&grouped)), Ok(grouped), words, taka]
        });
        self.show_results(id::NUMBER_RESULTS, results);
        self.say(id::NUMBER_NOTE, note);
        self.say(id::NUMBERS_SAID, "");
    }

    /// `Err` says why there is none.
    fn show_results(&self, first: i32, results: [Result<String, &str>; 4]) {
        for (at, result) in (first..).step_by(3).zip(results) {
            self.enable(at + 2, result.is_ok());
            self.set_text(at + 1, result.as_deref().unwrap_or_else(|why| why));
        }
    }

    fn digits_changed(&self) {
        self.begin(id::DIGITS);
        self.idle_digits();
    }

    fn idle_digits(&self) {
        let some = self.length(id::DIGITS) > 0;
        for button in [id::DIGITS_BANGLA, id::DIGITS_ENGLISH, id::DIGITS_COPY] {
            self.enable(button, some);
        }
    }

    fn change_digits(&self, change: fn(&str) -> String) {
        let text = self.text(id::DIGITS);
        let changed = change(&text);
        if changed == text {
            self.say(id::NUMBERS_SAID, "There are no such digits in this text.");
        } else {
            self.replace(id::DIGITS, 0, -1, &changed);
            // The button lost the focus while the box was empty for a moment.
            self.focus_on(id::DIGITS);
        }
    }

    // ---- dates ----

    fn show_date(&self) {
        let mut day = SYSTEMTIME::default();
        let chosen = &raw mut day as LPARAM;
        self.send(id::DATE, DTM_GETSYSTEMTIME, 0, chosen);
        if self.is_today.get() {
            let mut now = SYSTEMTIME::default();
            unsafe { GetLocalTime(&mut now) };
            if (now.wYear, now.wMonth, now.wDay) != (day.wYear, day.wMonth, day.wDay) {
                day = now;
                self.send(id::DATE, DTM_SETSYSTEMTIME, GDT_VALID as usize, &raw const day as LPARAM);
            }
        }
        let (year, month, day) = (i32::from(day.wYear), u32::from(day.wMonth), u32::from(day.wDay));
        let gregorian = calendar::gregorian_text(year, month, day).unwrap_or_default();
        let weekday = calendar::weekday(year, month, day).unwrap_or_default();
        const TOO_EARLY: &str = "Not shown for this day";
        let bangla = calendar::bangla_date(year, month, day).map(|d| d.to_string()).ok_or(TOO_EARLY);
        let both = bangla.clone().map(|bangla| format!("{bangla} বঙ্গাব্দ, {gregorian} খ্রিষ্টাব্দ"));
        let note = if bangla.is_ok() {
            ""
        } else {
            "Bangladesh changed the lengths of the months with the Bangla year 1426. For days before it, that is before \
             14 April 2019, no Bangla date is shown here."
        };
        self.show_results(id::DATE_RESULTS, [bangla, Ok(gregorian), Ok(weekday.to_string()), both]);
        self.say(id::DATE_NOTE, note);
        self.enable(id::TODAY, !self.is_today.get());
    }

    // ---- messages ----

    fn command(&self, control: i32, code: u32) {
        if layout::is_long_text(control) && code == EN_CHANGE && !self.replacing.get() {
            self.fit_scroll_bar(control);
        }
        match (control, code) {
            (id::NAV, LBN_SELCHANGE) => self.show_page(self.send(id::NAV, LB_GETCURSEL, 0, 0).max(0) as usize),
            (id::NAV, _) => {}
            (id::BIJOY_IN, EN_CHANGE) => {
                self.begin(id::BIJOY_IN);
                if self.length(id::BIJOY_IN) < LONG {
                    self.convert_bijoy();
                } else {
                    self.wait(BIJOY_WAITS, 300);
                }
            }
            (id::BANGLISH_IN, EN_CHANGE) => self.banglish_changed(),
            (id::FIX_TEXT, EN_CHANGE) => self.fix_changed(),
            (id::NUMBER, EN_CHANGE) => self.convert_number(),
            (id::DIGITS, EN_CHANGE) => self.digits_changed(),
            // Comes before or after the change.
            (id::BIJOY_IN | id::BANGLISH_IN | id::FIX_TEXT | id::DIGITS, EN_MAXTEXT) => {
                self.cut.set(control);
                self.begin(control);
            }
            (_, BN_CLICKED) => self.clicked(control),
            (_, EN_SETFOCUS | EN_KILLFOCUS) => self.focus_moved(control),
            _ => {}
        }
    }

    fn clicked(&self, button: i32) {
        const READY: &str = "Copied.";
        match button {
            id::TO_UNICODE | id::TO_BIJOY => self.direction_changed(),
            id::NEWER | id::OLDER => {
                self.begin(id::BIJOY_IN);
                self.convert_bijoy();
            }
            id::BIJOY_COPY => {
                self.convert_bijoy();
                let to_bijoy = self.is_checked(id::TO_BIJOY);
                let said = if to_bijoy { "Copied. Paste it and choose a Bijoy font such as SutonnyMJ." } else { READY };
                self.copy(&self.text(id::BIJOY_OUT), said);
            }
            id::BIJOY_SWAP => self.swap(),
            id::BIJOY_CLEAR => self.clear(id::BIJOY_IN),
            id::BANGLISH_COPY => self.copy(&self.text(id::BANGLISH_OUT), READY),
            id::BANGLISH_CLEAR => self.clear(id::BANGLISH_IN),
            id::FIX_APPLY => self.fix(),
            id::FIX_COPY => self.copy(&self.text(id::FIX_TEXT), READY),
            id::FIX_CLEAR => self.clear(id::FIX_TEXT),
            id::LOKKHO | id::LAKH => self.convert_number(),
            id::DIGITS_BANGLA => self.change_digits(numbers::bangla_digits),
            id::DIGITS_ENGLISH => self.change_digits(numbers::english_digits),
            id::DIGITS_COPY => self.copy(&self.text(id::DIGITS), READY),
            id::TODAY => {
                self.is_today.set(true);
                self.say(id::DATE_SAID, "");
                self.show_date();
            }
            _ => {
                let of = |first: i32| (first..first + 12).contains(&button) && (button - first) % 3 == 2;
                if of(id::DATE_RESULTS) {
                    // It may be past midnight.
                    self.show_date();
                }
                if of(id::NUMBER_RESULTS) || of(id::DATE_RESULTS) {
                    self.copy(&self.text(button - 1), READY);
                }
            }
        }
    }

    fn notified(&self, lparam: LPARAM) -> LRESULT {
        let header = unsafe { &*(lparam as *const NMHDR) };
        match (header.idFrom as i32, header.code) {
            (id::FIX_LIST, NM_CUSTOMDRAW) => return self.paint_list(unsafe { &*(lparam as *const NMLVCUSTOMDRAW) }),
            (_, NM_CUSTOMDRAW) if layout::class_of(header.hwndFrom) == "button" => {
                return self.paint_button(unsafe { &*(lparam as *const NMCUSTOMDRAW) });
            }
            (id::FIX_LIST, LVN_ITEMCHANGED) if !self.filling.get() => {
                let change = unsafe { &*(lparam as *const NMLISTVIEW) };
                let boxes = (change.uOldState ^ change.uNewState) & LVIS_STATEIMAGEMASK;
                if change.iItem >= 0 && change.uChanged & LVIF_STATE != 0 && boxes != 0 {
                    self.ticked(change.iItem as usize);
                }
            }
            (id::DATE, DTN_DATETIMECHANGE) => {
                self.is_today.set(false);
                self.say(id::DATE_SAID, "");
                self.show_date();
            }
            (id::FIX_LIST, NM_SETFOCUS | NM_KILLFOCUS) => self.focus_moved(id::FIX_LIST),
            (id::DATE, DTN_DROPDOWN) => self.dress_month(),
            _ => {}
        }
        0
    }

    fn timer(&self, timer: usize) {
        if timer != DAY {
            self.stop_waiting(timer);
        }
        match timer {
            BIJOY_WAITS => self.convert_bijoy(),
            BANGLISH_WAITS => self.worker.send(Job::Banglish(self.text(id::BANGLISH_IN))),
            FIX_WAITS => self.worker.send(Job::Flaws(self.text(id::FIX_TEXT))),
            _ => self.show_date(),
        }
    }
}

impl Drop for Ui {
    /// The controls are gone by now.
    fn drop(&mut self) {
        self.fonts.get().delete();
    }
}

/// Whether it is on the present page, even if the window itself is not up yet.
fn is_shown(control: HWND) -> bool {
    unsafe { GetWindowLongW(control, GWL_STYLE) as u32 & WS_VISIBLE != 0 }
}

/// What to say about a text beyond its conversion.
fn bijoy_note(text: &str, to_bijoy: bool, changed: bool, unknown: &[char]) -> String {
    let bangla = text.chars().filter(|c| ('\u{0980}'..='\u{09F1}').contains(c)).count();
    let others = text.chars().filter(|&c| c.is_alphanumeric() && !('\u{0964}'..='\u{09FE}').contains(&c)).count();
    let mut note = match (to_bijoy, bangla) {
        _ if text.trim().is_empty() => "",
        (true, 0) => "There is no Unicode Bangla in this text.",
        (true, _) => "Without a Bijoy font this looks like random letters.",
        (false, 0) => {
            "All of it is read as Bijoy, English words too. If you copy from Word, the web page can keep English apart."
        }
        (false, n) if n > others && !changed => "This is Unicode Bangla already. There is nothing to convert.",
        (false, _) => "Part of this is Unicode Bangla already and stays as it is.",
    }
    .to_string();
    if !unknown.is_empty() {
        let name =
            |&c: &char| if c.is_control() || c.is_whitespace() { format!("U+{:04X}", c as u32) } else { c.into() };
        let list: Vec<String> = unknown.iter().take(40).map(name).collect();
        let more = if unknown.len() > list.len() { " \u{2026}" } else { "" };
        note += &format!(" Could not be converted and left as they are: {}{more}", list.join("  "));
    }
    note.trim_start().to_string()
}

unsafe extern "system" fn on_message(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // Nothing to do before everything is there.
    let Some(ui) = UI.with_borrow(Clone::clone) else { return DefWindowProcW(window, message, wparam, lparam) };
    match message {
        WM_COMMAND => ui.command((wparam & 0xFFFF) as i32, (wparam >> 16) as u32),
        WM_NOTIFY => return ui.notified(lparam),
        WM_TIMER => ui.timer(wparam),
        WORK_DONE => ui.receive(),
        WM_SIZE if wparam != SIZE_MINIMIZED as usize => ui.lay_out(),
        WM_GETMINMAXINFO => layout::limit(&ui, &mut *(lparam as *mut MINMAXINFO)),
        WM_DPICHANGED => {
            let dpi = (wparam & 0xFFFF) as i32;
            ui.rescale(dpi, layout::text_scale(window, dpi), &*(lparam as *const RECT));
        }
        WM_PAINT => ui.paint(),
        WM_ERASEBKGND => return 1,
        WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT => return ui.color(wparam as HDC, lparam as HWND) as LRESULT,
        WM_CTLCOLORLISTBOX => return ui.nav_brush(wparam as HDC) as LRESULT,
        WM_DRAWITEM => {
            ui.paint_page_name(&*(lparam as *const DRAWITEMSTRUCT));
            return 1;
        }
        // The frame around a text box is part of it for the mouse.
        WM_LBUTTONDOWN => {
            let at = POINT { x: lparam as i16 as i32, y: (lparam >> 16) as i16 as i32 };
            if let Some(box_) = ui.box_around(at) {
                SetFocus(ui.control(box_));
            }
        }
        WM_SETCURSOR if wparam as HWND == window && lparam as u32 & 0xFFFF == HTCLIENT => {
            let mut at = POINT::default();
            GetCursorPos(&mut at);
            ScreenToClient(window, &mut at);
            let shape = if ui.box_around(at).is_some() { IDC_IBEAM } else { IDC_ARROW };
            SetCursor(LoadCursorW(null_mut(), shape));
            return 1;
        }
        WM_ACTIVATE => {
            if wparam & 0xFFFF == WA_INACTIVE as usize {
                let focus = GetFocus();
                if IsChild(window, focus) != 0 {
                    ui.focus.set(focus);
                }
            } else {
                ui.show_date();
            }
            return DefWindowProcW(window, message, wparam, lparam);
        }
        WM_SETFOCUS => {
            SetFocus(ui.focus.get());
        }
        // Text boxes with several lines ask for this when Tab is pressed.
        WM_NEXTDLGCTL => {
            let next = if lparam & 0xFFFF != 0 {
                wparam as HWND
            } else {
                GetNextDlgTabItem(window, GetFocus(), (wparam != 0) as i32)
            };
            SetFocus(next);
        }
        WM_SYSCOLORCHANGE | WM_SETTINGCHANGE | WM_THEMECHANGED | WM_DWMCOLORIZATIONCOLORCHANGED => {
            for &(_, control) in &ui.controls {
                SendMessageW(control, message, wparam, lparam);
            }
            let (dpi, mut now) = (ui.dpi.get(), RECT::default());
            let scale = layout::text_scale(window, dpi);
            if scale != ui.scale.get() && IsIconic(window) == 0 && GetWindowRect(window, &mut now) != 0 {
                ui.rescale(dpi, scale, &now);
            }
            let theme = Theme::now();
            if theme != ui.theme.get() {
                theme::dark_menus();
                ui.take_theme(theme);
            }
            ui.repaint();
        }
        WM_DESTROY => {
            UI.set(None);
            PostQuitMessage(0);
        }
        _ => return DefWindowProcW(window, message, wparam, lparam),
    }
    0
}
