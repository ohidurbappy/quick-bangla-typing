#![allow(clippy::missing_safety_doc)] // one contract for all, stated below
//! The engine behind a handful of plain WebAssembly exports, so the page needs
//! no generated glue.
//!
//! Strings are UTF-8. To pass one in, `alloc(len)` a buffer, fill it, and hand
//! over pointer and length; the callee frees it. Functions that return text
//! return its length and leave it at `result()` until the next call.

use bangla_core::{rules, Engine, Kind};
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
