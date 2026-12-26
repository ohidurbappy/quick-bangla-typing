//! The real window, driven by the messages that a user causes, on a desktop that
//! nobody sees and with a clipboard of its own.

use super::*;
use crate::clipboard::tests::{copy_text, on_own_station, pasted};
use std::time::{Duration, Instant};

#[test]
fn real_window() {
    on_own_station(concat!(module_path!(), "::real_window"), inside);
}

/// Handle messages until `done`, as the thread of the window does.
fn wait_for(ui: &Ui, what: &str, done: impl Fn() -> bool) {
    let start = Instant::now();
    let mut msg = MSG::default();
    while !done() {
        assert!(start.elapsed() < Duration::from_secs(60), "waited in vain for {what}");
        while unsafe { PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) } != 0 {
            ui.dispatch(&msg);
        }
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// As if pasted over everything.
fn enter(ui: &Ui, id: i32, text: &str) {
    ui.replace(id, 0, -1, text);
}

fn click(ui: &Ui, id: i32) {
    assert!(is_shown(ui, id), "{id} is hidden");
    assert!(is_enabled(ui, id), "{id} is disabled");
    ui.send(id, BM_CLICK, 0, 0);
}

fn is_enabled(ui: &Ui, id: i32) -> bool {
    unsafe { IsWindowEnabled(ui.control(id)) != 0 }
}

fn is_shown(ui: &Ui, id: i32) -> bool {
    super::is_shown(ui.control(id))
}

fn rect(ui: &Ui, id: i32) -> RECT {
    let mut r = RECT::default();
    unsafe {
        GetWindowRect(ui.control(id), &mut r);
        MapWindowPoints(null_mut(), ui.window, (&raw mut r).cast(), 2);
    }
    r
}

fn new() -> Rc<Ui> {
    let ui = Ui::create(String::new).unwrap();
    unsafe { ShowWindow(ui.window, SW_SHOWNORMAL) };
    ui
}

fn inside() {
    let ui = new();
    bijoy(&ui);
    banglish(&ui);
    fix(&ui);
    numbers(&ui);
    date(&ui);
    places(&ui);
    typing(&ui);
    lines(&ui);
    scroll_bars(&ui);
    keys(&ui);
    long_texts(&ui);
    unsafe { DestroyWindow(ui.window) };
    assert!(UI.with_borrow(Option::is_none));
    drop(ui);
    reopening();
}

fn bijoy(ui: &Ui) {
    ui.show_page(0);
    assert!(!is_enabled(ui, id::BIJOY_COPY) && !is_shown(ui, id::NEWER));
    enter(ui, id::BIJOY_IN, "Avgvi †mvbvi evsjv\r\nK…wl");
    assert_eq!(ui.text(id::BIJOY_OUT), "আমার সোনার বাংলা\r\nকৃষি");
    copy_text("something else");
    click(ui, id::BIJOY_COPY);
    assert_eq!(pasted(), "আমার সোনার বাংলা\r\nকৃষি");
    assert_eq!(ui.text(id::BIJOY_SAID), "Copied.");

    click(ui, id::BIJOY_SWAP);
    assert!(ui.is_checked(id::TO_BIJOY) && !ui.is_checked(id::TO_UNICODE) && is_shown(ui, id::OLDER));
    assert_eq!(ui.text(id::BIJOY_IN), "আমার সোনার বাংলা\r\nকৃষি");
    assert_eq!(ui.text(id::BIJOY_OUT), bijoy::from_unicode(&ui.text(id::BIJOY_IN), Fonts::Newer).text);
    assert_eq!(ui.text(id::BIJOY_SAID), "");
    enter(ui, id::BIJOY_IN, "রক্ষা");
    for (font, fonts) in [(id::OLDER, Fonts::Older), (id::NEWER, Fonts::Newer)] {
        click(ui, font);
        assert_eq!(ui.text(id::BIJOY_OUT), bijoy::from_unicode("রক্ষা", fonts).text);
    }
    // Bijoy already
    enter(ui, id::BIJOY_IN, "cÖ¯‘Z “K…wl”");
    assert_eq!(ui.text(id::BIJOY_OUT), "cÖ¯‘Z “K…wl”");
    assert!(ui.text(id::BIJOY_NOTE).contains("no Unicode Bangla"));
    enter(ui, id::BIJOY_IN, "কলম é 😀");
    assert!(ui.text(id::BIJOY_NOTE).contains("left as they are: é"), "{}", ui.text(id::BIJOY_NOTE));
    click(ui, id::TO_UNICODE);
    assert!(ui.text(id::BIJOY_NOTE).contains("already"));
    enter(ui, id::BIJOY_IN, "আমি Facebook এ আছি এবং ভালো আছি");
    assert!(ui.text(id::BIJOY_NOTE).starts_with("Part of this"));
    enter(ui, id::BIJOY_IN, "কলম é 😀");
    click(ui, id::BIJOY_CLEAR);
    assert_eq!((ui.text(id::BIJOY_IN), ui.text(id::BIJOY_OUT)), (String::new(), String::new()));
    assert!(!is_enabled(ui, id::BIJOY_CLEAR) && !is_enabled(ui, id::BIJOY_SWAP));
    ui.send(id::BIJOY_IN, WM_UNDO, 0, 0);
    assert_eq!(ui.text(id::BIJOY_IN), "কলম é 😀");
}

fn banglish(ui: &Ui) {
    ui.show_page(1);
    let shows = |text: &'static str| move || ui.text(id::BANGLISH_OUT) == text && is_enabled(ui, id::BANGLISH_COPY);
    enter(ui, id::BANGLISH_IN, "ami tomake bhalobashi.\r\nmail@example.com");
    assert!(!is_enabled(ui, id::BANGLISH_COPY));
    wait_for(ui, "Banglish", shows("আমি তোমাকে ভালোবাসি।\r\nmail@example.com"));
    click(ui, id::BANGLISH_COPY);
    assert_eq!(pasted(), "আমি তোমাকে ভালোবাসি।\r\nmail@example.com");

    // Another text while a long one is converted
    enter(ui, id::BANGLISH_IN, &"ami valo achi. ".repeat(1500));
    wait_for(ui, "progress", || ui.text(id::BANGLISH_NOTE).starts_with("Converting"));
    assert!(!is_enabled(ui, id::BANGLISH_COPY) && is_enabled(ui, id::BANGLISH_CLEAR));
    enter(ui, id::BANGLISH_IN, "tumi");
    wait_for(ui, "the new text", shows("তুমি"));
    assert!(!ui.text(id::BANGLISH_NOTE).starts_with("Converting"));
    enter(ui, id::BANGLISH_IN, "আমি");
    wait_for(ui, "Bangla", shows("আমি"));
    assert!(ui.text(id::BANGLISH_NOTE).contains("nothing to convert"));
    click(ui, id::BANGLISH_CLEAR);
    wait_for(ui, "nothing", || ui.text(id::BANGLISH_OUT).is_empty());
    assert!(!is_enabled(ui, id::BANGLISH_COPY));
}

fn fix(ui: &Ui) {
    ui.show_page(2);
    let rows = || ui.send(id::FIX_LIST, LVM_GETITEMCOUNT, 0, 0);
    let text = "😀 বড\u{9BC} ছোট, বড\u{9BC}\r\nদু:খ আমি\u{200B} ভালো |";
    enter(ui, id::FIX_TEXT, text);
    assert!(!is_enabled(ui, id::FIX_APPLY));
    wait_for(ui, "wrong characters", || rows() == 4);
    assert_eq!([0, 1, 2, 3].map(|i| ui.is_ticked(i)), [true, true, false, false]);
    assert_eq!(ui.text(id::FIX_APPLY), "&Make 3 changes");

    // A click anywhere before the text is one on the box.
    for x in [0, 12, 20, 29, 38] {
        let at = look::on_box(ui.control(id::FIX_LIST), (50 << 16 | x * ui.dpi.get() / 96) as LPARAM).unwrap();
        let mut hit = LVHITTESTINFO { pt: POINT { x: at as i16 as i32, y: 0 }, ..Default::default() };
        let mut row = RECT { left: LVIR_BOUNDS as i32, ..Default::default() };
        ui.send(id::FIX_LIST, LVM_GETITEMRECT, 1, &raw mut row as LPARAM);
        hit.pt.y = (row.top + row.bottom) / 2;
        assert_eq!((ui.send(id::FIX_LIST, LVM_HITTEST, 0, &raw mut hit as LPARAM), at >> 16), (1, 50));
        assert_eq!(hit.flags, LVHT_ONITEMSTATEICON, "at {x}");
    }

    // Not this one: and that is still so after the others are done.
    ui.tick(1, false);
    ui.tick(3, true);
    assert_eq!(ui.text(id::FIX_APPLY), "&Make 3 changes");
    click(ui, id::FIX_APPLY);
    let now = "😀 ব\u{9DC} ছোট, ব\u{9DC}\r\nদু:খ আমি\u{200B} ভালো ।";
    assert_eq!(ui.text(id::FIX_TEXT), now);
    assert!(ui.text(id::FIX_SAID).starts_with("3 changes made."));
    assert!(!is_enabled(ui, id::FIX_APPLY));
    wait_for(ui, "the rest", || rows() == 2);
    assert_eq!([0, 1].map(|i| ui.is_ticked(i)), [false, false]);
    assert!(!is_enabled(ui, id::FIX_APPLY));
    click(ui, id::FIX_COPY);
    assert_eq!(pasted(), now);
    ui.send(id::FIX_TEXT, WM_UNDO, 0, 0);
    assert_eq!(ui.text(id::FIX_TEXT), text);
    wait_for(ui, "all again", || rows() == 4);

    // The changes span the whole text, or are in the same word as a declined one.
    for (text, kinds, declined) in
        [("ড\u{9BC} আমি\u{200B} ভালো ড\u{9BC}", 2, 1), ("ক দ\u{9BE}\u{981}\u{981}ড\u{9BC}\u{9BE}ও", 2, 1)]
    {
        enter(ui, id::FIX_TEXT, text);
        wait_for(ui, "both kinds", || ui.found.borrow().0 == text);
        assert_eq!(rows(), kinds, "{:?}", ui.found.borrow().1);
        ui.tick(declined, false);
        click(ui, id::FIX_APPLY);
        let now = ui.text(id::FIX_TEXT);
        wait_for(ui, "the declined one", || ui.found.borrow().0 == now);
        assert_eq!((rows(), ui.is_ticked(0)), (1, false), "{now}");
    }

    enter(ui, id::FIX_TEXT, "সব ঠিক আছে।");
    wait_for(ui, "nothing wrong", || rows() == 0);
    assert!(ui.text(id::FIX_NOTE).starts_with("No wrong characters"));

    // More kinds than are shown: the rest comes when these are done.
    let letters = ["ক", "খ", "গ", "ঘ", "চ", "ছ", "জ", "ট", "ড", "ত", "থ", "দ"];
    let mut words = String::new();
    for a in letters {
        for b in letters {
            for c in letters {
                words += &format!("{a}{b}{c}\u{9BE}\u{9BE} ");
            }
        }
    }
    enter(ui, id::FIX_TEXT, &words);
    wait_for(ui, "many rows", || rows() == MOST_ROWS as isize);
    assert!(ui.text(id::FIX_NOTE).contains("of 1728 kinds"), "{}", ui.text(id::FIX_NOTE));
    ui.show_page(0);
    ui.show_page(2);
    // All of them with one key, and back.
    let key = |vk: u16| MSG {
        hwnd: ui.control(id::FIX_LIST),
        message: WM_KEYDOWN,
        wParam: vk as usize,
        ..Default::default()
    };
    let both = LVITEMW { stateMask: 3, state: LVIS_SELECTED | LVIS_FOCUSED, ..Default::default() };
    ui.send(id::FIX_LIST, LVM_SETITEMSTATE, 5, &raw const both as LPARAM);
    ui.dispatch(&key(VK_SPACE));
    assert_eq!(ui.text(id::FIX_APPLY), "&Make 999 changes");
    let all = LVITEMW { stateMask: LVIS_SELECTED, state: LVIS_SELECTED, ..Default::default() };
    ui.send(id::FIX_LIST, LVM_SETITEMSTATE, usize::MAX, &raw const all as LPARAM);
    ui.dispatch(&key(VK_SPACE));
    assert_eq!(ui.text(id::FIX_APPLY), "&Make 1000 changes");
    ui.dispatch(&key(VK_SPACE));
    assert!(!is_enabled(ui, id::FIX_APPLY));
    ui.dispatch(&key(VK_SPACE));
    while is_enabled(ui, id::FIX_APPLY) {
        click(ui, id::FIX_APPLY);
        let left = ui.text(id::FIX_TEXT);
        wait_for(ui, "the next ones", || ui.found.borrow().0 == left);
    }
    assert_eq!(ui.text(id::FIX_TEXT), words.replace("\u{9BE}\u{9BE}", "\u{9BE}"));
    enter(ui, id::FIX_TEXT, "");
    wait_for(ui, "nothing", || rows() == 0 && ui.found.borrow().0.is_empty());
}

fn numbers(ui: &Ui) {
    ui.show_page(3);
    let results = || [1, 4, 7, 10].map(|at| ui.text(id::NUMBER_RESULTS + at));
    assert_eq!(results(), [""; 4]);
    enter(ui, id::NUMBER, "1234567.50");
    assert_eq!(results()[..2], ["১২,৩৪,৫৬৭.৫০", "12,34,567.50"]);
    assert!(results()[3].starts_with("বারো লক্ষ চৌত্রিশ হাজার") && results()[3].ends_with("পঞ্চাশ পয়সা মাত্র"));
    click(ui, id::LAKH);
    assert!(results()[2].starts_with("বারো লাখ"));
    click(ui, id::NUMBER_RESULTS + 11);
    assert_eq!(pasted(), results()[3]);
    enter(ui, id::NUMBER, "-1.234");
    assert_eq!(results()[3], "Not an amount of money");
    assert!(!is_enabled(ui, id::NUMBER_RESULTS + 11) && is_enabled(ui, id::NUMBER_RESULTS + 8));
    enter(ui, id::NUMBER, "12 34");
    assert_eq!(results(), [""; 4]);
    assert!(ui.text(id::NUMBER_NOTE).contains("not clearly"));
    enter(ui, id::NUMBER, "");
    assert!(!ui.text(id::NUMBER_NOTE).contains("not clearly"));
    click(ui, id::LOKKHO);

    assert!(!is_enabled(ui, id::DIGITS_BANGLA));
    enter(ui, id::DIGITS, "Room 12\r\nকক্ষ ৩");
    click(ui, id::DIGITS_BANGLA);
    assert_eq!(ui.text(id::DIGITS), "Room ১২\r\nকক্ষ ৩");
    click(ui, id::DIGITS_BANGLA);
    assert!(ui.text(id::NUMBERS_SAID).contains("no such digits"));
    click(ui, id::DIGITS_ENGLISH);
    click(ui, id::DIGITS_COPY);
    assert_eq!(pasted(), "Room 12\r\nকক্ষ 3");
}

fn date(ui: &Ui) {
    ui.show_page(4);
    let results = || [1, 4, 7, 10].map(|at| ui.text(id::DATE_RESULTS + at));
    assert!(!is_enabled(ui, id::TODAY));
    let today = results();
    let choose = |year, month, day| {
        let day = SYSTEMTIME { wYear: year, wMonth: month, wDay: day, ..Default::default() };
        assert_ne!(ui.send(id::DATE, DTM_SETSYSTEMTIME, GDT_VALID as usize, &raw const day as LPARAM), 0);
        let change = NMHDR { hwndFrom: ui.control(id::DATE), idFrom: id::DATE as usize, code: DTN_DATETIMECHANGE };
        unsafe { SendMessageW(ui.window, WM_NOTIFY, id::DATE as usize, &raw const change as LPARAM) };
    };
    choose(2026, 12, 25);
    let both = "১০ পৌষ ১৪৩৩ বঙ্গাব্দ, ২৫ ডিসেম্বর ২০২৬ খ্রিষ্টাব্দ";
    assert_eq!(results(), ["১০ পৌষ ১৪৩৩", "২৫ ডিসেম্বর ২০২৬", "শুক্রবার", both]);
    click(ui, id::DATE_RESULTS + 11);
    assert_eq!(pasted(), both);
    choose(1971, 12, 16);
    assert_eq!(results()[2], "বৃহস্পতিবার");
    assert!(!is_enabled(ui, id::DATE_RESULTS + 2) && is_enabled(ui, id::DATE_RESULTS + 5));
    assert!(ui.text(id::DATE_NOTE).contains("1426"));
    // Does not go back to today by itself.
    ui.timer(DAY);
    assert_eq!(results()[2], "বৃহস্পতিবার");
    click(ui, id::TODAY);
    assert_eq!(results(), today);
}

/// On every page, at every size and scale: nothing is on top of something else
/// or outside, and every access key is there once.
fn places(ui: &Ui) {
    // The last ones are for texts that the user has made larger.
    for (dpi, scale) in [(96, 100), (120, 100), (144, 100), (192, 100), (288, 100), (96, 125), (120, 150), (96, 225)] {
        let (width, height) = (600 * dpi * scale / 9600, 490 * dpi * scale / 9600);
        ui.rescale(dpi, scale, &RECT { left: 0, top: 0, right: width, bottom: height });
        for (width, height) in [(width, height), (width * 2, height * 2)] {
            let flags = SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOSENDCHANGING;
            unsafe { SetWindowPos(ui.window, null_mut(), 0, 0, width, height, flags) };
            for (page, said) in SAID.into_iter().enumerate() {
                ui.show_page(page);
                for radio in [id::TO_UNICODE, id::TO_BIJOY] {
                    if page == 0 {
                        click(ui, radio);
                    }
                    place(ui, page, dpi * scale / 100);
                    ui.say(said, BUSY);
                    place(ui, page, dpi * scale / 100);
                    ui.say(said, "");
                }
            }
        }
    }
    let dpi = unsafe { GetDpiForWindow(ui.window) } as i32;
    ui.rescale(dpi, 100, &RECT { left: 0, top: 0, right: 800 * dpi / 96, bottom: 640 * dpi / 96 });
}

fn place(ui: &Ui, page: usize, dpi: i32) {
    let mut inside = RECT::default();
    unsafe { GetClientRect(ui.window, &mut inside) };
    let mut keys = Vec::new();
    let shown: Vec<(i32, RECT)> =
        ui.controls.iter().filter(|c| is_shown(ui, c.0)).map(|c| (c.0, rect(ui, c.0))).collect();
    assert!(shown.len() > 5);
    for &(id, _) in &ui.controls {
        assert!(id == id::NAV || !is_shown(ui, id) || id as usize / 100 == page + 1, "{id} is on page {page}");
        // Its access key would work.
        assert!(is_shown(ui, id) || !is_enabled(ui, id), "{id} is hidden but enabled");
    }
    for (i, &(id, r)) in shown.iter().enumerate() {
        let least = if [id::BIJOY_IN, id::BANGLISH_OUT, id::FIX_TEXT, id::FIX_LIST].contains(&id) { 90 } else { 12 };
        let least = if id == id::DIGITS { 34 } else { least };
        assert!(r.bottom - r.top >= least * dpi / 96, "{id} is too low at {dpi}: {}", r.bottom - r.top);
        assert!(
            r.left >= 0 && r.top >= 0 && r.right <= inside.right && r.bottom <= inside.bottom,
            "{id} is cut off at {dpi}: {:?} in {:?}",
            (r.left, r.top, r.right, r.bottom),
            (inside.right, inside.bottom)
        );
        for &(other, o) in &shown[i + 1..] {
            let apart = r.right <= o.left || o.right <= r.left || r.bottom <= o.top || o.bottom <= r.top;
            assert!(apart, "{id} and {other} overlap at {dpi}");
        }
        let label = ui.text(id);
        if ["static", "button"].contains(&&*layout::class_of(ui.control(id))) {
            keys.extend(
                label.split_once('&').and_then(|(_, rest)| rest.chars().next()).map(|c| c.to_ascii_lowercase()),
            );
        }
    }
    let all = keys.len();
    keys.sort_unstable();
    keys.dedup();
    assert_eq!(keys.len(), all, "an access key is used twice on page {page}");
}

fn typing(ui: &Ui) {
    let bangla = |id| takes_bangla(ui.control(id));
    ui.show_page(0);
    click(ui, id::TO_UNICODE);
    assert!(!bangla(id::BIJOY_IN) && !bangla(id::BANGLISH_IN) && !bangla(id::NUMBER) && !bangla(id::BIJOY_OUT));
    assert!(bangla(id::FIX_TEXT) && bangla(id::DIGITS) && !takes_bangla(ui.window) && !takes_bangla(null_mut()));
    click(ui, id::TO_BIJOY);
    assert!(bangla(id::BIJOY_IN));

    // Letters reach a text box, Esc does not close the window, Enter is a line.
    ui.show_page(2);
    enter(ui, id::FIX_TEXT, "");
    let press = |id, key: u16| {
        let msg =
            MSG { hwnd: ui.control(id), message: WM_KEYDOWN, wParam: key as usize, lParam: 1, ..Default::default() };
        ui.dispatch(&msg);
    };
    ui.send(id::FIX_TEXT, WM_CHAR, 'ক' as usize, 1);
    press(id::FIX_TEXT, VK_ESCAPE);
    press(id::FIX_TEXT, VK_RETURN);
    wait_for(ui, "a new line", || ui.text(id::FIX_TEXT) == "ক\r\n");
    assert_ne!(unsafe { IsWindow(ui.window) }, 0);
}

/// There is a scroll bar exactly when there is something to scroll.
fn scroll_bars(ui: &Ui) {
    let has = |id| unsafe { GetWindowLongW(ui.control(id), GWL_STYLE) as u32 & WS_VSCROLL != 0 };
    ui.show_page(0);
    click(ui, id::TO_UNICODE);
    let (short, long) = ("Avwg\r\n".repeat(2), "Avwg\r\n".repeat(100));
    // The note stays the same, so nothing else would look at the result.
    for (text, wanted) in [(&short, false), (&long, true), (&short, false), (&long, true)] {
        enter(ui, id::BIJOY_IN, text);
        assert_eq!((has(id::BIJOY_IN), has(id::BIJOY_OUT)), (wanted, wanted));
    }
    enter(ui, id::BIJOY_IN, "");
    copy_text(&long);
    ui.send(id::BIJOY_IN, WM_PASTE, 0, 0);
    assert!(has(id::BIJOY_IN) && has(id::BIJOY_OUT));
    enter(ui, id::BIJOY_IN, "");
    assert!(!has(id::BIJOY_IN) && !has(id::BIJOY_OUT));
    // The list makes room for its own.
    ui.show_page(2);
    for text in [
        "ক\u{9BE}\u{9BE}",
        "ক\u{9BE}\u{9BE} |",
        &["ক", "খ", "গ", "ঘ", "চ", "ছ", "জ", "ট", "ড", "ত"].map(|c| format!("{c}\u{9CD} দু:{c} ")).concat(),
    ] {
        enter(ui, id::FIX_TEXT, text);
        wait_for(ui, "the list", || ui.found.borrow().0 == *text);
        let style = unsafe { GetWindowLongW(ui.control(id::FIX_LIST), GWL_STYLE) } as u32;
        assert_eq!(style & WS_HSCROLL, 0, "{text}");
        let focused = ui.send(id::FIX_LIST, LVM_GETNEXTITEM, usize::MAX, LVNI_FOCUSED as LPARAM);
        assert!(focused == 0 || ui.found.borrow().1.is_empty());
    }
    enter(ui, id::FIX_TEXT, "");
}

/// Tab, the word keys, and the focus after the window was away.
fn keys(ui: &Ui) {
    let focus = || unsafe { GetFocus() };
    let press = |key: u16| {
        let msg = MSG { hwnd: focus(), message: WM_KEYDOWN, wParam: key as usize, lParam: 1, ..Default::default() };
        ui.dispatch(&msg);
    };
    let holding = |key: u16, f: &dyn Fn()| unsafe {
        let mut state = [0u8; 256];
        GetKeyboardState(state.as_mut_ptr());
        state[key as usize] = 0x80;
        SetKeyboardState(state.as_ptr());
        f();
        state[key as usize] = 0;
        SetKeyboardState(state.as_ptr());
    };
    for (page, first) in FIRST.into_iter().enumerate() {
        ui.show_page(page);
        for box_ in [first, id::DIGITS, id::FIX_TEXT] {
            if is_shown(ui, box_) && box_ != id::DATE {
                enter(ui, box_, "12 ami");
            }
        }
        unsafe { SetFocus(ui.control(first)) };
        let reachable = |c: &&(i32, HWND)| unsafe {
            super::is_shown(c.1) && IsWindowEnabled(c.1) != 0 && GetWindowLongW(c.1, GWL_STYLE) as u32 & WS_TABSTOP != 0
        };
        let around = |wanted: usize| {
            let mut seen = HashSet::new();
            for _ in 0..wanted {
                seen.insert(focus() as isize);
                press(VK_TAB);
                assert_eq!(ui.focus.get(), focus());
            }
            assert_eq!(seen.len(), wanted, "Tab does not reach everything on page {page}");
            assert_eq!(focus(), ui.control(first), "page {page}");
        };
        let wanted = ui.controls.iter().filter(reachable).count();
        assert!(wanted > 3);
        around(wanted);
        holding(VK_SHIFT, &|| around(wanted));
    }

    ui.show_page(2);
    unsafe { SetFocus(ui.control(id::FIX_TEXT)) };
    enter(ui, id::FIX_TEXT, "one two  three\r\nfour");
    let caret = || {
        let (mut start, mut end) = (0u32, 0u32);
        ui.send(id::FIX_TEXT, EM_GETSEL, &raw mut start as usize, &raw mut end as LPARAM);
        (start, end)
    };
    let go = |key: u16| {
        press(key);
        caret().1
    };
    ui.send(id::FIX_TEXT, EM_SETSEL, 0, 0);
    holding(VK_CONTROL, &|| {
        assert_eq!([0; 5].map(|_| go(VK_RIGHT)), [4, 9, 14, 16, 20]);
        assert_eq!([0; 5].map(|_| go(VK_LEFT)), [16, 14, 9, 4, 0]);
    });
    // The last word of a line, without the line end.
    let at = ui.send(id::FIX_TEXT, EM_POSFROMCHAR, 11, 0) + (4 << 16);
    ui.send(id::FIX_TEXT, WM_LBUTTONDBLCLK, 1, at);
    ui.send(id::FIX_TEXT, WM_LBUTTONUP, 0, at);
    assert_eq!(caret(), (9, 14));
    wait_for(ui, "the search", || ui.found.borrow().0 == ui.text(id::FIX_TEXT));

    ui.show_page(3);
    enter(ui, id::NUMBER, "500");
    unsafe { SetFocus(ui.control(id::DIGITS_BANGLA)) };
    click(ui, id::DIGITS_BANGLA);
    assert_eq!(focus(), ui.control(id::DIGITS));
}

/// Fonts are not left behind.
fn reopening() {
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetGuiResources, GR_GDIOBJECTS};
    let objects = || unsafe { GetGuiResources(GetCurrentProcess(), GR_GDIOBJECTS) };
    let open = || unsafe { DestroyWindow(new().window) };
    open();
    let before = objects();
    for _ in 0..5 {
        open();
    }
    assert!(objects() < before + 10, "{before} objects became {}", objects());
}

/// Lines end between words, never in them.
fn lines(ui: &Ui) {
    ui.show_page(2);
    let text = "গণপ্রজাতন্ত্রী বাংলাদেশের আন্তর্জাতিক সম্মেলনে কোটি  কোটি মানুষের কথা। ".repeat(20);
    enter(ui, id::FIX_TEXT, &text);
    let units: Vec<u16> = text.encode_utf16().collect();
    let count = ui.send(id::FIX_TEXT, EM_GETLINECOUNT, 0, 0) as usize;
    assert!(count > 5, "{count} lines");
    for line in 1..count {
        let start = ui.send(id::FIX_TEXT, EM_LINEINDEX, line, 0) as usize;
        assert!([0x20, 0x0A].contains(&units[start - 1]), "line {line} starts in a word");
    }
    // Where there is no space it still has to end somewhere.
    enter(ui, id::FIX_TEXT, &"ক".repeat(1000));
    assert!(ui.send(id::FIX_TEXT, EM_GETLINECOUNT, 0, 0) > 5);
    enter(ui, id::FIX_TEXT, "");
}

fn long_texts(ui: &Ui) {
    let time = |what: &str, most: u128, f: &dyn Fn()| {
        let start = Instant::now();
        f();
        let took = start.elapsed().as_millis();
        println!("{what}: {took} ms");
        assert!(took < most, "{what} took {took} ms");
    };
    let bangla = "আমার সোনার বাংলা, আমি তোমায় ভালোবাসি।\r\n".repeat(LONGEST / 4 / 41);
    ui.show_page(0);
    click(ui, id::TO_BIJOY);
    time("a long text into the box", 60_000, &|| enter(ui, id::BIJOY_IN, &bangla));
    time("a long text to Bijoy", 60_000, &|| ui.convert_bijoy());
    time("a long text back", 60_000, &|| ui.swap());
    assert_eq!(ui.length(id::BIJOY_OUT), bangla.encode_utf16().count());
    time("clearing it", 60_000, &|| ui.clear(id::BIJOY_IN));

    // Too long to paste, but a result may be longer.
    let most = "a".repeat(LONGEST - 1);
    enter(ui, id::BIJOY_IN, &most);
    assert_eq!(ui.text(id::BIJOY_SAID), "");
    copy_text("bcd");
    ui.send(id::BIJOY_IN, WM_PASTE, 0, 0);
    assert_eq!(ui.length(id::BIJOY_IN), LONGEST);
    assert!(ui.text(id::BIJOY_SAID).contains("cut off"));
    ui.replace(id::BIJOY_IN, 0, 0, "abc");
    assert_eq!(ui.length(id::BIJOY_IN), LONGEST + 3);
    enter(ui, id::BIJOY_IN, "a");
    assert_eq!(ui.text(id::BIJOY_SAID), "");

    ui.show_page(2);
    time("fixing a long text", 60_000, &|| {
        enter(ui, id::FIX_TEXT, &bangla);
        wait_for(ui, "the end", || ui.found.borrow().0.len() == bangla.len());
    });
}

/// Pictures of every page, for people to look at:
/// `BANGLA_KEYBOARD_PICTURES=<folder> cargo test -p bangla-windows pictures -- --ignored`.
/// On a desktop of the user's own window station, which has the themes but is
/// never shown. It must not touch the clipboard, which is the user's.
#[test]
#[ignore]
fn pictures() {
    use windows_sys::Win32::Foundation::GENERIC_ALL;
    use windows_sys::Win32::System::StationsAndDesktops::{CreateDesktopW, SetThreadDesktop};
    let folder = std::path::PathBuf::from(std::env::var_os("BANGLA_KEYBOARD_PICTURES").expect("where to put them"));
    let draw = |name: &str, theme: Theme| {
        let folder = folder.join(name);
        let desktop = wide(&format!("BanglaKeyboard-{name}"));
        std::thread::spawn(move || {
            unsafe {
                let desktop = CreateDesktopW(desktop.as_ptr(), null(), null(), 0, GENERIC_ALL, null());
                assert!(!desktop.is_null() && SetThreadDesktop(desktop) != 0);
            }
            draw_pages(&theme, &folder);
            draw_popups(&theme, &folder);
        })
    };
    let all = [
        draw("light", Theme::new(false, 0xFF00_67C0)),
        draw("dark", Theme::new(true, 0xFF4C_C2FF)),
        draw("contrast", Theme::with_contrast()),
    ];
    for thread in all {
        thread.join().unwrap();
    }
}

/// What the pictures of the Store listing are made of, at 150%:
/// `BANGLA_KEYBOARD_PICTURES=<folder> cargo test -p bangla-windows store_pictures -- --ignored`,
/// and then `node packaging/store/draw-listing.mjs <folder>`.
#[test]
#[ignore]
fn store_pictures() {
    use windows_sys::Win32::Foundation::GENERIC_ALL;
    use windows_sys::Win32::System::StationsAndDesktops::{CreateDesktopW, SetThreadDesktop};
    const DPI: i32 = 144;
    let folder = std::path::PathBuf::from(std::env::var_os("BANGLA_KEYBOARD_PICTURES").expect("where to put them"));
    std::fs::create_dir_all(&folder).unwrap();
    unsafe {
        let desktop = CreateDesktopW(w!("BanglaKeyboard-store"), null(), null(), 0, GENERIC_ALL, null());
        assert!(!desktop.is_null() && SetThreadDesktop(desktop) != 0);
    }
    let (light, dark) = (Theme::new(false, 0xFF00_67C0), Theme::new(true, 0xFF4C_C2FF));

    let ui = new();
    ui.take_theme(light);
    ui.rescale(DPI, 100, &RECT { left: 0, top: 0, right: 1290, bottom: 830 });
    let save = |name: &str| {
        ui.see_through.set(false);
        ui.repaint();
        let start = Instant::now();
        wait_for(&ui, "the last changes", move || start.elapsed() > Duration::from_millis(400));
        save_content(ui.window, &folder.join(format!("{name}.bmp")));
    };
    ui.show_page(0);
    enter(&ui, id::BIJOY_IN, "Avgvi †mvbvi evsjv\r\nAvwg †Zvgvq fv‡jvevwm|");
    save("bijoy");
    ui.show_page(1);
    enter(&ui, id::BANGLISH_IN, "ami tomake bhalobashi.\r\ntumi kemon acho?\r\namra kal bari jabo.");
    wait_for(&ui, "Banglish", || is_enabled(&ui, id::BANGLISH_COPY));
    save("banglish");
    ui.show_page(2);
    enter(&ui, id::FIX_TEXT, "বড\u{9BC} বাডি\u{9BC}, দু:খ আমি\u{200B} ভালো |\r\nঅামার হঠাত্ মনে পড়ল।");
    wait_for(&ui, "rows", || ui.send(id::FIX_LIST, LVM_GETITEMCOUNT, 0, 0) > 2);
    save("fix");
    ui.show_page(3);
    enter(&ui, id::NUMBER, "1234567.50");
    enter(&ui, id::DIGITS, "১২ জন, 34 টি");
    save("numbers");
    unsafe { DestroyWindow(ui.window) };

    let engine = bangla_core::Engine::new(crate::MODEL).unwrap();
    for (name, before, roman) in
        [("first", "", "amar"), ("letter", "আমি তোমাকে ", "bhalobashi"), ("message", "তুমি ", "kemon")]
    {
        let view = view_while_typing(&engine, before, roman);
        for (look, theme) in [("light", &light), ("dark", &dark)] {
            save_popup(&view, theme, DPI, &folder.join(format!("popup-{name}-{look}.bmp")));
        }
    }
}

/// What the popup shows after `roman` was typed behind `before`.
fn view_while_typing(engine: &bangla_core::Engine, before: &str, roman: &str) -> crate::draw::Panel {
    use crate::composer::{Item, View};
    let items = engine.suggest(before, roman, 7);
    let items =
        items.iter().map(|s| Item { text: s.text.clone(), completion: s.kind == bangla_core::Kind::Completion });
    crate::draw::Panel::View(View::Word { roman: roman.into(), items: items.collect(), selected: 0 })
}

fn save_popup(panel: &crate::draw::Panel, theme: &Theme, dpi: i32, path: &std::path::Path) {
    let style = crate::draw::Style::new(dpi);
    let layout = style.layout(panel, Default::default());
    let mut canvas = style.paint(panel, &layout, theme, false, None);
    let rows = canvas.pixels().chunks_exact(layout.size.cx as usize).rev();
    let bits = rows.flatten().flat_map(|p| p.to_le_bytes()).collect();
    write_picture(path, layout.size.cx, layout.size.cy, bits);
}

fn draw_pages(theme: &Theme, folder: &std::path::Path) {
    std::fs::create_dir_all(folder).unwrap();
    let ui = new();
    ui.take_theme(*theme);
    ui.show_page(0);
    let save = |name: &str| {
        // There is no Mica on this desktop.
        ui.see_through.set(false);
        ui.repaint();
        wait_for(&ui, "the last changes", {
            let start = Instant::now();
            move || start.elapsed() > Duration::from_millis(400)
        });
        save_picture(ui.window, &folder.join(format!("{name}.bmp")));
    };
    enter(&ui, id::BIJOY_IN, "Avgvi †mvbvi evsjv\r\nAvwg †Zvgvq fv‡jvevwm|");
    save("bijoy-1");
    ui.swap();
    enter(&ui, id::BIJOY_IN, "আমার সোনার বাংলা\r\nআমি তোমায় ভালোবাসি। café");
    save("bijoy-2");
    ui.show_page(1);
    save("banglish-1");
    enter(&ui, id::BANGLISH_IN, "ami tomake bhalobashi.\r\ntumi kemon acho? kal office e jabo.");
    save("banglish-2");
    ui.show_page(2);
    save("fix-1");
    enter(&ui, id::FIX_TEXT, "বড\u{9BC} বড\u{9BC} বাডি\u{9BC}, দু:খ আমি\u{200B} ভালো |\r\nঅামার হঠাত্ মনে পড়ল।");
    save("fix-2");
    let long = "গণপ্রজাতন্ত্রী বাংলাদেশের প্রধানমন্ত্রী আন্তর্জাতিক সম্মেলনে অংশগ্রহণ করেছেন এবং কোটি কোটি মানুষের কথা বলেছেন। ";
    enter(&ui, id::FIX_TEXT, &long.repeat(12));
    save("fix-3");
    ui.show_page(3);
    enter(&ui, id::NUMBER, "1234567.50");
    enter(&ui, id::DIGITS, "১২ জন, 34 টি");
    save("numbers-1");
    enter(&ui, id::NUMBER, "987654321987654321987");
    save("numbers-2");
    ui.show_page(4);
    save("date");
    ui.send(id::DATE, WM_SYSKEYDOWN, VK_DOWN as usize, 1 << 29);
    let month = ui.send(id::DATE, DTM_GETMONTHCAL, 0, 0) as HWND;
    assert!(!month.is_null());
    save_picture(unsafe { GetParent(month) }, &folder.join("month.bmp"));
    ui.send(id::DATE, DTM_CLOSEMONTHCAL, 0, 0);
    // For someone who uses the keyboard
    let keys = (UISF_HIDEFOCUS | UISF_HIDEACCEL) << 16 | UIS_CLEAR;
    unsafe { SendMessageW(ui.window, WM_CHANGEUISTATE, keys as usize, 0) };
    ui.enable(id::BIJOY_COPY, true);
    for (page, control) in [(0, id::BIJOY_COPY), (0, id::NAV), (3, id::NUMBER_RESULTS + 2), (3, id::LOKKHO)] {
        ui.show_page(page);
        unsafe { SetFocus(ui.control(control)) };
        save(&format!("keys-{control}"));
    }
    ui.show_page(2);
    let one = LVITEMW { stateMask: 3, state: LVIS_SELECTED | LVIS_FOCUSED, ..Default::default() };
    enter(&ui, id::FIX_TEXT, "বড\u{9BC} দু:খ আমি\u{200B} ভালো |");
    wait_for(&ui, "rows", || ui.send(id::FIX_LIST, LVM_GETITEMCOUNT, 0, 0) > 2);
    ui.send(id::FIX_LIST, LVM_SETITEMSTATE, 1, &raw const one as LPARAM);
    unsafe { SetFocus(ui.control(id::FIX_LIST)) };
    save("keys-list");
    for dpi in [96, 192] {
        ui.rescale(dpi, 100, &RECT { left: 0, top: 0, right: 600 * dpi / 96, bottom: 490 * dpi / 96 });
        for (page, name) in ["bijoy", "banglish", "fix", "numbers", "date"].into_iter().enumerate() {
            ui.show_page(page);
            save(&format!("small-{dpi}-{name}"));
        }
    }
    ui.rescale(96, 150, &RECT { left: 0, top: 0, right: 900, bottom: 735 });
    for page in [3, 4] {
        ui.show_page(page);
        save(&format!("large-texts-{page}"));
    }
    unsafe { DestroyWindow(ui.window) };
}

fn draw_popups(theme: &Theme, folder: &std::path::Path) {
    use crate::composer::{Item, View};
    use crate::draw::{Panel, Style};
    let words = ["আমার", "আমর", "আমরা", "আমাদের", "আমারই"];
    let items = words.map(|w| Item { text: w.into(), completion: w.len() > 15 }).to_vec();
    let panels = [
        ("word", Panel::View(View::Word { roman: "amar".into(), items, selected: 0 })),
        ("next", Panel::View(View::Next(vec!["সোনার".into(), "মনে".into(), "বাংলা".into()]))),
        ("bangla", Panel::Mode { bangla: true }),
        ("english", Panel::Mode { bangla: false }),
    ];
    for dpi in [96, 192] {
        let style = Style::new(dpi);
        for (name, panel) in &panels {
            let layout = style.layout(panel, Default::default());
            let mut canvas = style.paint(panel, &layout, theme, true, Some(2));
            let rows = canvas.pixels().chunks_exact(layout.size.cx as usize).rev();
            let bits = rows.flatten().flat_map(|p| p.to_le_bytes()).collect();
            write_picture(&folder.join(format!("popup-{dpi}-{name}.bmp")), layout.size.cx, layout.size.cy, bits);
        }
    }
}

/// `bits` begin with the lowest row.
fn write_picture(path: &std::path::Path, width: i32, height: i32, bits: Vec<u8>) {
    let mut file = b"BM".to_vec();
    for n in [54 + bits.len() as u32, 0, 54, 40, width as u32, height as u32, 1 | 32 << 16, 0, 0, 0, 0, 0, 0] {
        file.extend(n.to_le_bytes());
    }
    file.extend(bits);
    std::fs::write(path, file).unwrap();
}

fn save_picture(window: HWND, path: &std::path::Path) {
    let mut r = RECT::default();
    unsafe { GetWindowRect(window, &mut r) };
    print_window(window, r, 0, path);
}

/// Without the frame.
fn save_content(window: HWND, path: &std::path::Path) {
    let mut r = RECT::default();
    unsafe { GetClientRect(window, &mut r) };
    print_window(window, r, windows_sys::Win32::Storage::Xps::PW_CLIENTONLY, path);
}

fn print_window(window: HWND, r: RECT, flags: u32, path: &std::path::Path) {
    use windows_sys::Win32::Storage::Xps::PrintWindow;
    unsafe {
        let (width, height) = (r.right - r.left, r.bottom - r.top);
        let screen = GetDC(null_mut());
        let dc = CreateCompatibleDC(screen);
        let bitmap = CreateCompatibleBitmap(screen, width, height);
        let old = SelectObject(dc, bitmap);
        assert_ne!(PrintWindow(window, dc, flags), 0);
        SelectObject(dc, old);
        let header = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: height,
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        };
        let mut info = BITMAPINFO { bmiHeader: header, ..Default::default() };
        let mut bits = vec![0u8; (width * height * 4) as usize];
        assert_ne!(GetDIBits(dc, bitmap, 0, height as u32, bits.as_mut_ptr().cast(), &mut info, DIB_RGB_COLORS), 0);
        write_picture(path, width, height, bits);
        DeleteObject(bitmap);
        DeleteDC(dc);
        ReleaseDC(null_mut(), screen);
    }
}
