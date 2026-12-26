//! The clipboard belongs to a window station. The real calls are tested in a
//! process that has moved to another one, never on the clipboard of the user.

use super::*;
use crate::convert::{self, Conversion};
use bangla_core::bijoy::{self, Fonts};
use std::io::Write;
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::mpsc;
use std::time::Instant;
use windows_sys::Win32::Foundation::{GetLastError, GENERIC_ALL, HANDLE, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::StationsAndDesktops::*;
use windows_sys::Win32::System::Threading::{CreateMutexW, GetCurrentThreadId, WaitForSingleObject, CREATE_NO_WINDOW};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

fn units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

#[test]
fn text_ends_at_the_zero() {
    assert_eq!(text_in(&units("আমি\r\n\0junk"), 100).unwrap(), "আমি\r\n");
    assert_eq!(text_in(&units("no zero"), 100).unwrap(), "no zero");
    assert_eq!(text_in(&[0xD83D, 0xDE00, 0], 2).unwrap(), "\u{1F600}");
    assert_eq!(text_in(&[0x41, 0xD83D, 0], 2).unwrap(), "A\u{FFFD}");
}

#[test]
fn only_real_text_counts() {
    for nothing in ["", "\0", "\0junk", " \r\n\t\0"] {
        assert_eq!(text_in(&units(nothing), 100), Err(Problem::NoText));
    }
    assert!(text_in(&units("12345\0and more"), 5).is_ok());
    assert_eq!(text_in(&units("123456\0"), 5), Err(Problem::TooLong));
}

#[test]
fn permissions_are_32_bits() {
    assert!(is_no(&[0, 0]) && is_no(&[0, 0, 7, 7]) && is_no(&[]));
    assert!(!is_no(&[1, 0]) && !is_no(&[0, 1]));
}

const INSIDE: &str = "BANGLA_KEYBOARD_OWN_STATION";
const SKIPPED: i32 = 77;
/// The desktop that every thread of the inner process has to be on.
static DESKTOP: AtomicIsize = AtomicIsize::new(0);

#[test]
fn real_calls() {
    on_own_station(concat!(module_path!(), "::real_calls"), inside);
}

/// Run `inside` in another process, where neither the clipboard nor the screen
/// is that of the user. `test` is the path of the test that calls this.
pub fn on_own_station(test: &str, inside: fn()) {
    if std::env::var_os(INSIDE).is_some() {
        // `output` below shows what the parent needs to know.
        if let Err(why) = move_out() {
            eprintln!("{why}");
            std::process::exit(SKIPPED);
        }
        inside();
        println!("all checks done");
        return;
    }
    let test = test.split_once("::").unwrap().1;
    let result = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", test, "--nocapture"])
        .env(INSIDE, "1")
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&result.stdout) + String::from_utf8_lossy(&result.stderr);
    if result.status.code() == Some(SKIPPED) {
        // Straight to stderr: the test runner hides what passing tests print.
        let _ = writeln!(std::io::stderr(), "\n*** SKIPPED, {test} is NOT TESTED ***\n{said}");
        return;
    }
    assert!(result.status.success() && said.contains("all checks done"), "{said}");
}

fn name_of(object: HANDLE) -> String {
    let mut name = [0u16; 256];
    let mut size = 0;
    let bytes = size_of_val(&name) as u32;
    unsafe { GetUserObjectInformationW(object, UOI_NAME, name.as_mut_ptr().cast(), bytes, &mut size) };
    String::from_utf16_lossy(&name[..(size as usize / 2).saturating_sub(1)])
}

fn desktop_name() -> String {
    format!("BanglaKeyboardTest{}", std::process::id())
}

/// Go to a window station that is not the user's, with a clipboard of its own.
fn move_out() -> Result<(), String> {
    let failed = |what: &str| format!("{what}: error {}", unsafe { GetLastError() });
    unsafe {
        // Without administrator rights there is one such station per sign-in, so
        // tests that run at the same time take turns. Windows ends the turn.
        let turn = CreateMutexW(null(), 0, w!("BanglaKeyboardClipboardTest"));
        if WaitForSingleObject(turn, 60_000) > 0x80 {
            return Err("another run of this test does not end".to_string());
        }
        let theirs = GetProcessWindowStation();
        let access = 0x37F; // WINSTA_ALL_ACCESS
        let ours = CreateWindowStationW(null(), 0, access, null());
        if ours.is_null() || SetProcessWindowStation(ours) == 0 {
            return Err(failed("no window station"));
        }
        let (now, before) = (name_of(GetProcessWindowStation()), name_of(theirs));
        if now == before || now.eq_ignore_ascii_case("WinSta0") || now.is_empty() {
            return Err(format!("still on the window station {now:?}, was on {before:?}"));
        }
        let mut flags = USEROBJECTFLAGS::default();
        let size = size_of_val(&flags) as u32;
        let known = GetUserObjectInformationW(ours, UOI_FLAGS, (&raw mut flags).cast(), size, null_mut());
        const WSF_VISIBLE: u32 = 1;
        if known == 0 || flags.dwFlags & WSF_VISIBLE != 0 {
            return Err(format!("the window station {now:?} may be visible"));
        }
        let desktop =
            CreateDesktopW(crate::tray::wide(&desktop_name()).as_ptr(), null(), null(), 0, GENERIC_ALL, null());
        if desktop.is_null() {
            return Err(failed("no desktop"));
        }
        DESKTOP.store(desktop as isize, Ordering::Relaxed);
        enter_desktop()?;
        println!("on {now}\\{}, was on {before}", desktop_name());
    }
    Ok(())
}

/// Threads start on the desktop of the user, whatever the process has done, and
/// their clipboard is that of their desktop.
fn enter_desktop() -> Result<(), String> {
    unsafe {
        let moved = SetThreadDesktop(DESKTOP.load(Ordering::Relaxed) as HDESK) != 0;
        let now = name_of(GetThreadDesktop(GetCurrentThreadId()));
        if moved && now == desktop_name() {
            Ok(())
        } else {
            Err(format!("a thread is on the desktop {now:?}"))
        }
    }
}

/// Another program. It says when it is ready, and then waits to be told to end.
fn elsewhere(f: impl FnOnce(&dyn Fn()) + Send + 'static) -> std::thread::JoinHandle<()> {
    let (ready, started) = mpsc::channel();
    let thread = std::thread::spawn(move || {
        enter_desktop().unwrap();
        f(&|| ready.send(()).unwrap());
    });
    started.recv().unwrap();
    thread
}

/// Copy something as another program would, in these formats.
fn copy(formats: &[(u32, &[u16])]) {
    let owner = Owner::new().unwrap();
    let _open = Open::by(owner.0).unwrap();
    unsafe {
        assert_ne!(EmptyClipboard(), 0);
        for (format, units) in formats {
            let memory = GlobalAlloc(GMEM_MOVEABLE, 2 * units.len());
            GlobalLock(memory).cast::<u16>().copy_from_nonoverlapping(units.as_ptr(), units.len());
            GlobalUnlock(memory);
            assert!(!SetClipboardData(*format, memory).is_null());
        }
    }
}

pub fn copy_text(text: &str) {
    copy(&[(TEXT, &crate::tray::wide(text))]);
}

/// Everything in the memory of the text on the clipboard.
fn raw_text() -> Option<Vec<u16>> {
    let _open = Open::by(null_mut()).unwrap();
    data(TEXT, <[u16]>::to_vec)
}

pub fn pasted() -> String {
    read(usize::MAX).unwrap().text
}

fn format(name: &str) -> u32 {
    unsafe { RegisterClipboardFormatW(crate::tray::wide(name).as_ptr()) }
}

fn inside() {
    round_trip();
    nothing_there();
    private_content();
    changed_meanwhile();
    in_use();
    on_demand();
    promise_not_kept();
    from_choice_to_report();
}

fn round_trip() {
    let html = format("HTML Format");
    copy(&[(html, &[0x41, 0x42]), (TEXT, &crate::tray::wide("Avgvi 😀\r\n"))]);
    let copied = read(100).unwrap();
    assert_eq!(copied.text, "Avgvi 😀\r\n");
    let text = "আমার 😀\r\n";
    replace(&copied, text).unwrap();
    assert_eq!(pasted(), text);
    let raw = raw_text().unwrap();
    assert_eq!(&raw[..=units(text).len()], crate::tray::wide(text));
    assert_eq!(unsafe { IsClipboardFormatAvailable(html) }, 0, "the old text is still there in another format");

    // From a few bytes to many pages.
    for i in 0..500 {
        let long = format!("{i} {}", "আ".repeat(i * 40));
        replace(&read(usize::MAX).unwrap(), &long).unwrap();
        assert_eq!(pasted(), long);
    }

    copy(&[(TEXT, &units("no zero at the end, sixteen by16"))]);
    assert_eq!(pasted().trim_end_matches('\u{FFFD}').get(..15), Some("no zero at the "));
}

fn nothing_there() {
    copy(&[]);
    assert_eq!(read(100), Err(Problem::NoText));
    copy(&[(format("Some picture"), &[1, 2, 3])]);
    assert_eq!(read(100), Err(Problem::NoText));
    copy_text("");
    assert_eq!(read(100), Err(Problem::NoText));
    copy_text("123456");
    assert_eq!(read(5), Err(Problem::TooLong));
    assert!(read(6).is_ok());
}

fn private_content() {
    let secret = crate::tray::wide("ami");
    let marked = |mark: &str, value: &[u16]| {
        copy(&[(TEXT, &secret), (format(mark), value)]);
        read(100).map(|c| c.text)
    };
    assert_eq!(marked("ExcludeClipboardContentFromMonitorProcessing", &[1, 0]), Err(Problem::Private));
    assert_eq!(marked("ExcludeClipboardContentFromMonitorProcessing", &[0, 0]), Err(Problem::Private));
    assert_eq!(marked("Clipboard Viewer Ignore", &[1]), Err(Problem::Private));
    for permission in ["CanIncludeInClipboardHistory", "CanUploadToCloudClipboard"] {
        assert_eq!(marked(permission, &[0, 0]), Err(Problem::Private));
        assert_eq!(marked(permission, &[1, 0]), Ok("ami".to_string()));
    }
    // Untouched, whatever is chosen.
    marked("CanIncludeInClipboardHistory", &[0, 0]).unwrap_err();
    let sequence = unsafe { GetClipboardSequenceNumber() };
    let report = convert::run(Conversion::BanglishToBangla, "");
    assert!(report.text.contains("private"), "{report:?}");
    assert_eq!(unsafe { GetClipboardSequenceNumber() }, sequence);

    // Marked only after it was read.
    copy_text("ami");
    let copied = read(100).unwrap();
    marked("Clipboard Viewer Ignore", &[1]).unwrap_err();
    assert_eq!(replace(&copied, "আমি"), Err(Problem::Changed));
}

fn changed_meanwhile() {
    copy_text("first");
    let copied = read(100).unwrap();
    copy_text("second");
    assert_eq!(replace(&copied, "প্রথম"), Err(Problem::Changed));
    assert_eq!(pasted(), "second");
    copy_text("a much longer text than the first one was");
    assert_eq!(replace(&copied, "প্রথম"), Err(Problem::Changed));
    copy(&[]);
    assert_eq!(replace(&copied, "প্রথম"), Err(Problem::Changed));
    assert_eq!(raw_text(), None);
    // A format is added to the same text, or that is copied again: the result is
    // still the right one.
    copy_text("first");
    let copied = read(100).unwrap();
    {
        let _open = Open::by(null_mut()).unwrap();
        let memory = Memory::holding("<b>first</b>").unwrap();
        assert!(!unsafe { SetClipboardData(format("HTML Format"), memory.0) }.is_null());
        std::mem::forget(memory);
    }
    assert_ne!(unsafe { GetClipboardSequenceNumber() }, copied.sequence);
    replace(&copied, "প্রথম").unwrap();
    copy_text("first");
    replace(&copied, "প্রথম").unwrap();
    assert_eq!(pasted(), "প্রথম");
}

fn in_use() {
    let hold = |at_most| {
        let (let_go, told) = mpsc::channel::<()>();
        let other = elsewhere(move |ready| {
            let owner = Owner::new().unwrap();
            let _open = Open::by(owner.0).unwrap();
            ready();
            let _ = told.recv_timeout(at_most);
        });
        (other, let_go)
    };
    copy_text("ami");
    let copied = read(100).unwrap();
    let (other, _let_go) = hold(Duration::from_millis(200));
    replace(&copied, "আমি").unwrap();
    other.join().unwrap();
    assert_eq!(pasted(), "আমি");

    let copied = read(100).unwrap();
    let (other, let_go) = hold(Duration::from_secs(60));
    let start = Instant::now();
    assert_eq!(read(100), Err(Problem::Busy));
    assert_eq!(replace(&copied, "tumi"), Err(Problem::Busy));
    assert!(start.elapsed() < Duration::from_secs(10), "gave up after {:?}", start.elapsed());
    drop(let_go);
    other.join().unwrap();
    assert_eq!(pasted(), "আমি");
}

/// Word and Excel put nothing but promises on the clipboard, and keep them when
/// someone asks.
fn on_demand() {
    unsafe extern "system" fn answer(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        match message {
            WM_RENDERFORMAT => {
                let memory = Memory::holding("ami").unwrap();
                assert!(!SetClipboardData(wparam as u32, memory.0).is_null());
                std::mem::forget(memory);
            }
            // The clipboard was emptied, so the program is done.
            WM_DESTROYCLIPBOARD => PostQuitMessage(0),
            _ => return DefWindowProcW(window, message, wparam, lparam),
        }
        0
    }
    let other = elsewhere(|ready| {
        let owner = Owner::new().unwrap();
        unsafe {
            SetWindowLongPtrW(owner.0, GWLP_WNDPROC, answer as *const () as isize);
            {
                let _open = Open::by(owner.0).unwrap();
                EmptyClipboard();
                SetClipboardData(TEXT, null_mut());
                SetClipboardData(format("HTML Format"), null_mut());
            }
            ready();
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                DispatchMessageW(&msg);
            }
        }
    });
    let copied = read(100).unwrap();
    assert_eq!(copied.text, "ami");
    // Someone else, such as the clipboard history, asks for another format.
    {
        let _open = Open::by(null_mut()).unwrap();
        assert!(data(format("HTML Format"), |_| ()).is_some());
    }
    replace(&copied, "আমি").unwrap();
    other.join().unwrap();
    assert_eq!(pasted(), "আমি");
}

/// A program that hangs is the same to us, only half a minute later.
fn promise_not_kept() {
    let other = elsewhere(|ready| {
        let owner = Owner::new().unwrap();
        {
            let _open = Open::by(owner.0).unwrap();
            unsafe {
                EmptyClipboard();
                SetClipboardData(TEXT, null_mut());
            }
        }
        ready();
        let mut msg = MSG::default();
        // The window does nothing when it is asked for the text.
        while unsafe { IsClipboardFormatAvailable(TEXT) } != 0 {
            unsafe {
                PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE);
            }
            sleep(Duration::from_millis(1));
        }
    });
    assert_eq!(read(100), Err(Problem::NoAnswer));
    let report = convert::run(Conversion::BijoyToUnicode, "");
    assert!(report.text.contains("did not hand over"), "{report:?}");
    copy(&[]);
    other.join().unwrap();
}

fn from_choice_to_report() {
    copy_text("ami tomake bhalobashi.");
    let report = convert::run(Conversion::BanglishToBangla, "");
    assert_eq!((report.title, pasted().as_str()), ("Converted to Bangla", "আমি তোমাকে ভালোবাসি।"));

    let sequence = unsafe { GetClipboardSequenceNumber() };
    let report = convert::run(Conversion::BanglishToBangla, "");
    assert_eq!(report.title, "Nothing to convert");
    assert_eq!(unsafe { GetClipboardSequenceNumber() }, sequence);

    copy(&[]);
    assert_eq!(convert::run(Conversion::BijoyToUnicode, "").title, "Nothing to convert");

    // The wrong one of two neighbours in the menu.
    for fonts in [Fonts::Newer, Fonts::Older] {
        for text in ["cÖ¯‘Z K…wl wbe©vPb", "cÖ¯‘Z K…wl ৳500।", "“Hello” – it’s fine…"] {
            copy_text(text);
            assert_eq!(convert::run(Conversion::UnicodeToBijoy(fonts), "").title, "Nothing to convert");
            assert_eq!(pasted(), text);
        }
    }

    for (conversion, text, converted) in [
        (Conversion::BijoyToUnicode, "Avgvi evsjv", bijoy::to_unicode("Avgvi evsjv")),
        (Conversion::UnicodeToBijoy(Fonts::Newer), "রক্ষা", bijoy::from_unicode("রক্ষা", Fonts::Newer)),
        (Conversion::UnicodeToBijoy(Fonts::Older), "রক্ষা", bijoy::from_unicode("রক্ষা", Fonts::Older)),
    ] {
        copy_text(text);
        let report = convert::run(conversion, "");
        assert_eq!(report.title == "Nothing to convert", converted.text == text, "{report:?}");
        assert!(!report.text.contains(&converted.text));
        assert_eq!(pasted(), converted.text);
    }
}
