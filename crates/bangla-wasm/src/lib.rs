#![allow(clippy::missing_safety_doc)] // one contract for all, stated below
//! The engine behind a handful of plain WebAssembly exports, so the page needs
//! no generated glue.
//!
//! Strings are UTF-8. To pass one in, `alloc(len)` a buffer, fill it, and hand
//! over pointer and length; the callee frees it. Functions that return text
//! return its length and leave it at `result()` until the next call.

use bangla_core::bijoy::{self, Converted, Fonts};
use bangla_core::clean::{self, Why};
use bangla_core::numbers::{self, Lakh, Number};
use bangla_core::{calendar, rules, Engine, Kind};
use std::cell::RefCell;

thread_local! {
    static ENGINE: RefCell<Option<Engine>> = const { RefCell::new(None) };
    static RESULT: RefCell<String> = const { RefCell::new(String::new()) };
}

#[no_mangle]
pub extern "C" fn alloc(len: usize) -> *mut u8 {
    Box::into_raw(vec![0u8; len].into_boxed_slice()) as *mut u8
}

/// # Safety
/// `ptr` must come from `alloc(len)` and not have been passed in before.
unsafe fn take(ptr: *mut u8, len: usize) -> Vec<u8> {
    Box::from_raw(std::ptr::slice_from_raw_parts_mut(ptr, len)).into_vec()
}

unsafe fn take_text(ptr: *mut u8, len: usize) -> String {
    String::from_utf8(take(ptr, len)).unwrap_or_default()
}

fn give(text: String) -> usize {
    RESULT.with(|r| {
        *r.borrow_mut() = text;
        r.borrow().len()
    })
}

fn with<R: Default>(f: impl FnOnce(&mut Engine) -> R) -> R {
    ENGINE.with(|e| e.borrow_mut().as_mut().map(f).unwrap_or_default())
}

#[no_mangle]
pub extern "C" fn result() -> *const u8 {
    RESULT.with(|r| r.borrow().as_ptr())
}

/// Load the model file. Returns the number of words, or 0 if it is unusable.
///
/// # Safety
/// Here and in every function below, each buffer must come from `alloc` with
/// the same length and be passed only once.
#[no_mangle]
pub unsafe extern "C" fn load(ptr: *mut u8, len: usize) -> usize {
    let engine = Engine::new(&take(ptr, len));
    let words = engine.as_ref().map_or(0, |e| e.model().word_count());
    ENGINE.with(|e| *e.borrow_mut() = engine);
    words
}

/// Suggestions, best first, one per line: `m` (match), `c` (completion) or
/// `l` (literal), then the word.
#[no_mangle]
pub unsafe extern "C" fn suggest(
    before: *mut u8,
    before_len: usize,
    typed: *mut u8,
    typed_len: usize,
    max: usize,
) -> usize {
    let (before, typed) = (take_text(before, before_len), take_text(typed, typed_len));
    let list = with(|e| e.suggest(&before, &typed, max));
    let line = |s: &bangla_core::Suggestion| {
        let kind = match s.kind {
            Kind::Match => 'm',
            Kind::Completion => 'c',
            Kind::Literal => 'l',
        };
        format!("{kind}{}", s.text)
    };
    give(list.iter().map(line).collect::<Vec<_>>().join("\n"))
}

/// Likely next words, one per line.
#[no_mangle]
pub unsafe extern "C" fn predict(before: *mut u8, before_len: usize, max: usize) -> usize {
    let before = take_text(before, before_len);
    give(with(|e| e.predict(&before, max)).join("\n"))
}

/// Whole text at once, taking the best word every time.
#[no_mangle]
pub unsafe extern "C" fn convert(ptr: *mut u8, len: usize) -> usize {
    let text = take_text(ptr, len);
    give(with(|e| e.convert(&text)))
}

/// Remember that `word` was chosen for `typed` (may be empty) after `before`.
#[no_mangle]
pub unsafe extern "C" fn learn(
    before: *mut u8,
    before_len: usize,
    typed: *mut u8,
    typed_len: usize,
    word: *mut u8,
    word_len: usize,
) {
    let (before, typed) = (take_text(before, before_len), take_text(typed, typed_len));
    let word = take_text(word, word_len);
    with(|e| e.learn(&before, &typed, &word));
}

#[no_mangle]
pub unsafe extern "C" fn forget(word: *mut u8, word_len: usize) {
    let word = take_text(word, word_len);
    with(|e| e.forget(&word));
}

/// Everything learned so far, as text for `import_user`.
#[no_mangle]
pub extern "C" fn export_user() -> usize {
    give(with(|e| e.export_user()))
}

/// Replace what has been learned; an empty string clears it.
#[no_mangle]
pub unsafe extern "C" fn import_user(data: *mut u8, len: usize) {
    let data = take_text(data, len);
    with(|e| e.import_user(&data));
}

/// Dictionary-free transliteration of one word by the fixed scheme.
#[no_mangle]
pub unsafe extern "C" fn transliterate(ptr: *mut u8, len: usize) -> usize {
    give(rules::transliterate(&take_text(ptr, len)))
}

/// What a non-letter key types. `prev` is the code point before the caret, or 0.
#[no_mangle]
pub extern "C" fn punctuation(prev: u32, c: u32) -> u32 {
    let prev = char::from_u32(prev).filter(|&p| p != '\0');
    char::from_u32(c).map_or(c, |c| rules::punctuation(prev, c) as u32)
}

// ---- tools for finished text; all but `convert_part` work without a model ----

/// `convert` for part of a text that was not typed with this keyboard in mind: `!`
/// if there was a word to convert or `?` if not, then the result.
#[no_mangle]
pub unsafe extern "C" fn convert_part(ptr: *mut u8, len: usize) -> usize {
    let text = take_text(ptr, len);
    let (text, changed) = with(|e| e.convert_part(&text));
    give(format!("{}{text}", if changed { '!' } else { '?' }))
}

/// A line of the characters that could not be converted, then the text.
fn give_converted(Converted { text, unknown }: Converted) -> usize {
    // The line ends the list, so a line break cannot be in it.
    let unknown: String = unknown.into_iter().filter(|c| !matches!(c, '\n' | '\r')).collect();
    give(format!("{unknown}\n{text}"))
}

#[no_mangle]
pub unsafe extern "C" fn bijoy_to_unicode(ptr: *mut u8, len: usize) -> usize {
    give_converted(bijoy::to_unicode(&take_text(ptr, len)))
}

#[no_mangle]
pub unsafe extern "C" fn unicode_to_bijoy(ptr: *mut u8, len: usize, older: u32) -> usize {
    let fonts = if older != 0 { Fonts::Older } else { Fonts::Newer };
    give_converted(bijoy::from_unicode(&take_text(ptr, len), fonts))
}

/// What to clean up, one change per line: a letter for the reason, `!` if it is
/// sure or `?` if not, then start and length in UTF-16 units and the
/// replacement, separated by tabs.
#[no_mangle]
pub unsafe extern "C" fn find_flaws(ptr: *mut u8, len: usize) -> usize {
    let text = take_text(ptr, len);
    let known = |w: &str| with(|e| e.knows(w));
    let mut lines = String::new();
    let (mut at, mut units) = (0, 0);
    let mut advance = |to: usize| {
        units += text[at..to].encode_utf16().count();
        at = to;
        units
    };
    for edit in clean::find(&text, &known) {
        let why = match edit.why {
            Why::Letter => 'l',
            Why::Invisible => 'i',
            Why::Sign => 's',
            Why::KhandaTa => 't',
            Why::Visarga => 'v',
            Why::Danda => 'd',
        };
        let sure = if edit.sure { '!' } else { '?' };
        let start = advance(edit.start);
        let length = advance(edit.end) - start;
        lines += &format!("{why}{sure}{start}\t{length}\t{}\n", edit.to);
    }
    give(lines)
}

#[no_mangle]
pub unsafe extern "C" fn digits(ptr: *mut u8, len: usize, bangla: u32) -> usize {
    let text = take_text(ptr, len);
    give(if bangla != 0 { numbers::bangla_digits(&text) } else { numbers::english_digits(&text) })
}

/// Four lines: the number with commas in Bangla and in English digits, in
/// words, and as an amount of money. A line is empty if there is no such form,
/// and everything is if this is not a number.
#[no_mangle]
pub unsafe extern "C" fn number(ptr: *mut u8, len: usize, lakh: u32) -> usize {
    let lakh = if lakh != 0 { Lakh::Lakh } else { Lakh::Lokkho };
    let Some(n) = Number::parse(&take_text(ptr, len)) else { return give(String::new()) };
    let grouped = n.grouped();
    let words = n.words(lakh).unwrap_or_default();
    let taka = n.taka(lakh).unwrap_or_default();
    give(format!("{}\n{grouped}\n{words}\n{taka}", numbers::bangla_digits(&grouped)))
}

/// Three lines: the Bangla date (empty if it is too early for the present
/// calendar), the Gregorian one, and the weekday. Empty if there is no such day.
#[no_mangle]
pub extern "C" fn date(year: i32, month: u32, day: u32) -> usize {
    let (Some(gregorian), Some(weekday)) =
        (calendar::gregorian_text(year, month, day), calendar::weekday(year, month, day))
    else {
        return give(String::new());
    };
    let bangla = calendar::bangla_date(year, month, day).map(|d| d.to_string()).unwrap_or_default();
    give(format!("{bangla}\n{gregorian}\n{weekday}"))
}
