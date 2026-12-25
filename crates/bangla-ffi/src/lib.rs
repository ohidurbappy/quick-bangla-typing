//! The C interface, documented for its users in `include/bangla.h`.
//!
//! The model is compiled in, so the library is a single file. A lock makes every
//! call safe from any thread: callers in garbage-collected languages rarely know
//! which thread they are on.
#![allow(clippy::missing_safety_doc)] // the contract is in the header

use bangla_core::{rules, Engine, Kind};
use std::ffi::{c_char, CStr, CString};
use std::sync::{PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard};

static MODEL: &[u8] = include_bytes!("../../../model/bangla.model");

pub struct BanglaEngine(RwLock<Engine>);

impl BanglaEngine {
    fn read(&self) -> RwLockReadGuard<'_, Engine> {
        self.0.read().unwrap_or_else(PoisonError::into_inner)
    }

    fn write(&self) -> RwLockWriteGuard<'_, Engine> {
        self.0.write().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Null reads as empty, and invalid UTF-8 as replacement characters.
unsafe fn text(s: *const c_char) -> String {
    if s.is_null() {
        return String::new();
    }
    CStr::from_ptr(s).to_string_lossy().into_owned()
}

fn give(s: String) -> *mut c_char {
    // Input came from C strings and so has no zero bytes; neither has the output.
    CString::new(s).unwrap_or_default().into_raw()
}

#[no_mangle]
pub extern "C" fn bangla_version() -> *const c_char {
    concat!(env!("CARGO_PKG_VERSION"), "\0").as_ptr().cast()
}

#[no_mangle]
pub extern "C" fn bangla_new() -> *mut BanglaEngine {
    match Engine::new(MODEL) {
        Some(engine) => Box::into_raw(Box::new(BanglaEngine(RwLock::new(engine)))),
        None => std::ptr::null_mut(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn bangla_free(engine: *mut BanglaEngine) {
    if !engine.is_null() {
        drop(Box::from_raw(engine));
    }
}

#[no_mangle]
pub unsafe extern "C" fn bangla_string_free(s: *mut c_char) {
    if !s.is_null() {
        drop(CString::from_raw(s));
    }
}

#[no_mangle]
pub unsafe extern "C" fn bangla_convert(engine: *const BanglaEngine, input: *const c_char) -> *mut c_char {
    match engine.as_ref() {
        Some(e) => give(e.read().convert(&text(input))),
        None => std::ptr::null_mut(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn bangla_suggest(
    engine: *const BanglaEngine,
    before: *const c_char,
    typed: *const c_char,
    max: usize,
) -> *mut c_char {
    let Some(e) = engine.as_ref() else { return std::ptr::null_mut() };
    let lines: Vec<String> = e
        .read()
        .suggest(&text(before), &text(typed), max)
        .into_iter()
        .map(|s| {
            let kind = match s.kind {
                Kind::Match => 'm',
                Kind::Completion => 'c',
                Kind::Literal => 'l',
            };
            format!("{kind}{}", s.text)
        })
        .collect();
    give(lines.join("\n"))
}

#[no_mangle]
pub unsafe extern "C" fn bangla_predict(engine: *const BanglaEngine, before: *const c_char, max: usize) -> *mut c_char {
    match engine.as_ref() {
        Some(e) => give(e.read().predict(&text(before), max).join("\n")),
        None => std::ptr::null_mut(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn bangla_learn(
    engine: *mut BanglaEngine,
    before: *const c_char,
    typed: *const c_char,
    word: *const c_char,
) {
    if let Some(e) = engine.as_ref() {
        e.write().learn(&text(before), &text(typed), &text(word));
    }
}

#[no_mangle]
pub unsafe extern "C" fn bangla_forget(engine: *mut BanglaEngine, word: *const c_char) {
    if let Some(e) = engine.as_ref() {
        e.write().forget(&text(word));
    }
}

#[no_mangle]
pub unsafe extern "C" fn bangla_export_learned(engine: *const BanglaEngine) -> *mut c_char {
    match engine.as_ref() {
        Some(e) => give(e.read().export_user()),
        None => std::ptr::null_mut(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn bangla_import_learned(engine: *mut BanglaEngine, data: *const c_char) {
    if let Some(e) = engine.as_ref() {
        e.write().import_user(&text(data));
    }
}

#[no_mangle]
pub unsafe extern "C" fn bangla_transliterate(typed: *const c_char) -> *mut c_char {
    give(rules::transliterate(&text(typed)))
}

#[no_mangle]
pub extern "C" fn bangla_punctuation(previous: u32, c: u32) -> u32 {
    let previous = char::from_u32(previous).filter(|&p| p != '\0');
    char::from_u32(c).map_or(c, |c| rules::punctuation(previous, c) as u32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ptr::null;

    unsafe fn taken(s: *mut c_char) -> String {
        let copy = text(s);
        bangla_string_free(s);
        copy
    }

    #[test]
    fn a_session() {
        unsafe {
            let e = bangla_new();
            assert_eq!(taken(bangla_convert(e, c"ami tomake bhalobashi.".as_ptr())), "আমি তোমাকে ভালোবাসি।");
            let list = taken(bangla_suggest(e, c"আমি ".as_ptr(), c"tomake".as_ptr(), 5));
            assert_eq!(list.lines().next(), Some("mতোমাকে"));
            assert_eq!(taken(bangla_predict(e, c"আমি তোমাকে ".as_ptr(), 3)).lines().count(), 3);

            bangla_learn(e, c"".as_ptr(), c"jhingtukoli".as_ptr(), c"ঝিংটুকলি".as_ptr());
            let saved = bangla_export_learned(e);
            let other = bangla_new();
            bangla_import_learned(other, saved);
            bangla_string_free(saved);
            assert_eq!(taken(bangla_convert(other, c"jhingtukoli".as_ptr())), "ঝিংটুকলি");
            bangla_forget(other, c"ঝিংটুকলি".as_ptr());
            assert_eq!(taken(bangla_export_learned(other)), "");
            bangla_free(e);
            bangla_free(other);
            assert_eq!(taken(bangla_transliterate(c"Taka".as_ptr())), "টাকা");
            assert_eq!(bangla_punctuation('ি' as u32, '.' as u32), '।' as u32);
        }
    }

    #[test]
    fn nulls_and_nonsense() {
        unsafe {
            assert!(bangla_convert(null(), null()).is_null());
            bangla_free(std::ptr::null_mut());
            bangla_string_free(std::ptr::null_mut());
            let e = bangla_new();
            assert_eq!(taken(bangla_suggest(e, null(), null(), 7)), "");
            assert_eq!(taken(bangla_convert(e, null())), "");
            taken(bangla_convert(e, c"\xff\xfeami".as_ptr()));
            bangla_free(e);
        }
    }

    #[test]
    fn many_threads() {
        let e = bangla_new() as usize;
        std::thread::scope(|s| {
            for i in 0..8 {
                s.spawn(move || unsafe {
                    let e = e as *mut BanglaEngine;
                    for _ in 0..20 {
                        bangla_learn(e, null(), c"ali".as_ptr(), c"আলি".as_ptr());
                        assert!(!taken(bangla_suggest(e, null(), c"bangla".as_ptr(), 1 + i)).is_empty());
                    }
                });
            }
        });
        unsafe { bangla_free(e as *mut BanglaEngine) };
    }
}
