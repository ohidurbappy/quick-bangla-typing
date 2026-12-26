//! Reading and replacing the text on the clipboard. Any of this may have to
//! wait for other programs, so it is not for the threads of `hook` and `main`.

use std::ptr::{null, null_mut};
use std::thread::sleep;
use std::time::Duration;
use windows_sys::core::w;
use windows_sys::Win32::Foundation::{GlobalFree, HGLOBAL, HWND};
use windows_sys::Win32::System::DataExchange::*;
use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE};
use windows_sys::Win32::System::Ole::CF_UNICODETEXT;
use windows_sys::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, HWND_MESSAGE};

const TEXT: u32 = CF_UNICODETEXT as u32;

/// Another program may have the clipboard open, usually for a moment.
const TRIES: u32 = 20;
const PAUSE: Duration = Duration::from_millis(50);

/// Why the clipboard was left as it was.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem {
    NoText,
    /// The program it came from had only promised the text, and did not hand it
    /// over. Windows waits half a minute for that.
    NoAnswer,
    /// More characters than asked for.
    TooLong,
    /// Marked by the program it came from, such as a password manager.
    Private,
    /// Another program has it open.
    Busy,
    /// Something else was copied in the meantime.
    Changed,
    /// Windows did not take the text.
    Refused,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Copied {
    pub text: String,
    sequence: u32,
}

/// The copied text, if it has at most `limit` UTF-16 units.
pub fn read(limit: usize) -> Result<Copied, Problem> {
    let _open = Open::by(null_mut())?;
    look(limit)
}

/// Put `text` on the clipboard, whatever is there now.
pub fn write(text: &str) -> Result<(), Problem> {
    let memory = Memory::holding(text)?;
    let owner = Owner::new()?;
    let _open = Open::by(owner.0)?;
    fill(memory)
}

/// Put `text` in the place of `copied` and of every other form it was copied in.
pub fn replace(copied: &Copied, text: &str) -> Result<(), Problem> {
    let memory = Memory::holding(text)?;
    let owner = Owner::new()?;
    let _open = Open::by(owner.0)?;
    // A new number alone does not mean a new text: a program may have added
    // another format, or handed over one that it had only promised.
    if unsafe { GetClipboardSequenceNumber() } != copied.sequence
        && look(copied.text.len()).map(|now| now.text).as_ref() != Ok(&copied.text)
    {
        return Err(Problem::Changed);
    }
    fill(memory)
}

/// With the clipboard open, let `memory` be all there is.
fn fill(memory: Memory) -> Result<(), Problem> {
    unsafe {
        if EmptyClipboard() == 0 || SetClipboardData(TEXT, memory.0).is_null() {
            return Err(Problem::Refused);
        }
    }
    // It belongs to Windows now.
    std::mem::forget(memory);
    Ok(())
}

/// `read`, with the clipboard already open.
fn look(limit: usize) -> Result<Copied, Problem> {
    if is_private() {
        return Err(Problem::Private);
    }
    if unsafe { IsClipboardFormatAvailable(TEXT) } == 0 {
        return Err(Problem::NoText);
    }
    let text = data(TEXT, |units| text_in(units, limit)).ok_or(Problem::NoAnswer)??;
    // Only now: the number may count the text as new once it is handed over.
    Ok(Copied { text, sequence: unsafe { GetClipboardSequenceNumber() } })
}

/// The block of memory may be larger than the text, which ends with a zero.
fn text_in(units: &[u16], limit: usize) -> Result<String, Problem> {
    let units = units.split(|&u| u == 0).next().unwrap_or_default();
    if units.len() > limit {
        return Err(Problem::TooLong);
    }
    let text = String::from_utf16_lossy(units);
    if text.trim().is_empty() {
        return Err(Problem::NoText);
    }
    Ok(text)
}

/// Whether the content is not to be kept in the clipboard history, synced, or
/// seen by programs that watch the clipboard.
fn is_private() -> bool {
    let format = |name| unsafe { RegisterClipboardFormatW(name) };
    let present = |format| unsafe { IsClipboardFormatAvailable(format) != 0 };
    let marks = [w!("ExcludeClipboardContentFromMonitorProcessing"), w!("Clipboard Viewer Ignore")];
    // These hold a 32-bit yes or no.
    let permissions = [w!("CanIncludeInClipboardHistory"), w!("CanUploadToCloudClipboard")];
    marks.into_iter().any(|name| present(format(name)))
        || permissions.into_iter().map(format).any(|f| present(f) && data(f, is_no).unwrap_or(true))
}

fn is_no(units: &[u16]) -> bool {
    units.iter().take(2).all(|&u| u == 0)
}

/// Look at one format of the open clipboard. The memory stays with Windows.
fn data<R>(format: u32, f: impl FnOnce(&[u16]) -> R) -> Option<R> {
    unsafe {
        let memory = GetClipboardData(format);
        if memory.is_null() {
            return None;
        }
        let start = GlobalLock(memory);
        if start.is_null() {
            return None;
        }
        let result = f(std::slice::from_raw_parts(start.cast(), GlobalSize(memory) / size_of::<u16>()));
        GlobalUnlock(memory);
        Some(result)
    }
}

/// The clipboard, open until dropped.
struct Open;

impl Open {
    fn by(owner: HWND) -> Result<Open, Problem> {
        for attempt in 0..TRIES {
            if attempt > 0 {
                sleep(PAUSE);
            }
            if unsafe { OpenClipboard(owner) } != 0 {
                return Ok(Open);
            }
        }
        Err(Problem::Busy)
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        unsafe { CloseClipboard() };
    }
}

/// Whoever fills the clipboard needs a window. Not the main one: it would be
/// sent messages, which this thread would then wait for.
struct Owner(HWND);

impl Owner {
    fn new() -> Result<Owner, Problem> {
        let (class, parent) = (w!("STATIC"), HWND_MESSAGE);
        let window =
            unsafe { CreateWindowExW(0, class, null(), 0, 0, 0, 0, 0, parent, null_mut(), null_mut(), null()) };
        if window.is_null() {
            return Err(Problem::Refused);
        }
        Ok(Owner(window))
    }
}

impl Drop for Owner {
    fn drop(&mut self) {
        unsafe { DestroyWindow(self.0) };
    }
}

/// A block in the form the clipboard takes, freed unless it was handed over.
struct Memory(HGLOBAL);

impl Memory {
    /// `text` and the zero that ends it.
    fn holding(text: &str) -> Result<Memory, Problem> {
        let units = crate::tray::wide(text);
        unsafe {
            let memory = Memory(GlobalAlloc(GMEM_MOVEABLE, size_of_val(units.as_slice())));
            let to = GlobalLock(memory.0);
            if to.is_null() {
                return Err(Problem::Refused);
            }
            to.cast::<u16>().copy_from_nonoverlapping(units.as_ptr(), units.len());
            GlobalUnlock(memory.0);
            Ok(memory)
        }
    }
}

impl Drop for Memory {
    fn drop(&mut self) {
        unsafe { GlobalFree(self.0) };
    }
}

#[cfg(test)]
pub mod tests;
