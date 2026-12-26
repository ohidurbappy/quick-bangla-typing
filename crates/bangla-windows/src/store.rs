//! What survives a restart: settings and learned words, as text files in the
//! user's profile, and the entry that starts the program with Windows.

use crate::keys::Shortcut;
use crate::package;
use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::ptr::null_mut;
use windows_sys::core::{w, PCWSTR};
use windows_sys::Win32::System::Registry::*;

const SETTINGS: &str = "settings.txt";
const LEARNED: &str = "learned.txt";
/// Far more than the engine keeps; a bigger file is not ours.
const MAX_FILE: u64 = 4 << 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    pub bangla: bool,
    pub shortcut: Shortcut,
    pub learning: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { bangla: true, shortcut: Shortcut::CtrlSpace, learning: true }
    }
}

impl Settings {
    /// Anything missing or unreadable keeps its default.
    fn parse(text: &str) -> Settings {
        let mut s = Settings::default();
        for (key, value) in text.lines().filter_map(|l| l.split_once('=')) {
            match (key.trim(), value.trim()) {
                ("mode", "bangla") => s.bangla = true,
                ("mode", "english") => s.bangla = false,
                ("learning", "on") => s.learning = true,
                ("learning", "off") => s.learning = false,
                ("shortcut", name) => {
                    s.shortcut = Shortcut::ALL.into_iter().find(|k| k.name() == name).unwrap_or(s.shortcut);
                }
                _ => {}
            }
        }
        s
    }

    fn to_text(self) -> String {
        let mode = if self.bangla { "bangla" } else { "english" };
        let learning = if self.learning { "on" } else { "off" };
        format!("mode={mode}\nshortcut={}\nlearning={learning}\n", self.shortcut.name())
    }
}

#[derive(Clone)]
pub struct Store {
    folder: PathBuf,
}

impl Store {
    pub fn open() -> Store {
        let folder = match std::env::var_os("BANGLA_KEYBOARD_DATA") {
            Some(folder) if !folder.is_empty() => return Store { folder: folder.into() },
            _ => PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("BanglaKeyboard"),
        };
        match package::data_folder() {
            Some(own) => {
                let store = Store { folder: own };
                store.take_over(&Store { folder });
                store
            }
            None => Store { folder },
        }
    }

    /// Go on with what a downloaded copy of the program has saved, the first time.
    fn take_over(&self, other: &Store) {
        if self.read(SETTINGS).is_none() && self.read(LEARNED).is_none() {
            for name in [LEARNED, SETTINGS] {
                if let Some(text) = other.read(name) {
                    let _ = self.write(name, &text);
                }
            }
        }
    }

    /// `None` on the first run.
    pub fn settings(&self) -> Option<Settings> {
        self.read(SETTINGS).map(|text| Settings::parse(&text))
    }

    pub fn learned(&self) -> String {
        self.read(LEARNED).unwrap_or_default()
    }

    pub fn save_settings(&self, settings: Settings) -> io::Result<()> {
        self.write(SETTINGS, &settings.to_text())
    }

    pub fn save_learned(&self, words: &str) -> io::Result<()> {
        self.write(LEARNED, words)
    }

    fn read(&self, name: &str) -> Option<String> {
        let mut bytes = Vec::new();
        File::open(self.folder.join(name)).ok()?.take(MAX_FILE).read_to_end(&mut bytes).ok()?;
        Some(String::from_utf8_lossy(&bytes).into_owned())
    }

    /// Replace the file in one step: a crash leaves the old one or the new one.
    fn write(&self, name: &str, text: &str) -> io::Result<()> {
        fs::create_dir_all(&self.folder)?;
        let new = self.folder.join(format!("{name}.new"));
        let mut file = File::create(&new)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        drop(file);
        fs::rename(new, self.folder.join(name))
    }
}

const RUN: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
const RUN_NAME: PCWSTR = w!("BanglaKeyboard");
/// Tells a start with Windows from a start by the user.
pub const AT_STARTUP: &str = "--startup";

fn run_command(exe: &Path) -> Vec<u16> {
    let command = [OsStr::new("\""), exe.as_os_str(), OsStr::new("\" "), OsStr::new(AT_STARTUP)];
    command.iter().flat_map(|part| part.encode_wide()).chain([0]).collect()
}

/// Whether Windows starts this very file: the exe may have been moved.
pub fn starts_with_windows(root: HKEY, exe: &Path) -> bool {
    let mut value = [0u16; 1024];
    let mut size = size_of_val(&value) as u32;
    let found = unsafe {
        RegGetValueW(root, RUN, RUN_NAME, RRF_RT_REG_SZ, null_mut(), value.as_mut_ptr().cast(), &mut size) == 0
    };
    found && value[..size as usize / 2] == run_command(exe)
}

pub fn start_with_windows(root: HKEY, exe: &Path, on: bool) -> io::Result<()> {
    let result = unsafe {
        if on {
            let command = run_command(exe);
            RegSetKeyValueW(root, RUN, RUN_NAME, REG_SZ, command.as_ptr().cast(), 2 * command.len() as u32)
        } else {
            let mut key = null_mut();
            match RegOpenKeyExW(root, RUN, 0, KEY_SET_VALUE, &mut key) {
                0 => {
                    let result = RegDeleteValueW(key, RUN_NAME);
                    RegCloseKey(key);
                    result
                }
                error => error,
            }
        }
    };
    if result == 0 {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(result as i32))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store(name: &str) -> Store {
        let folder = std::env::temp_dir().join(format!("bangla-keyboard-test-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        Store { folder }
    }

    #[test]
    fn settings_round_trip() {
        for shortcut in Shortcut::ALL {
            let s = Settings { bangla: false, shortcut, learning: false };
            assert_eq!(Settings::parse(&s.to_text()), s);
        }
    }

    #[test]
    fn damaged_settings_fall_back() {
        assert_eq!(Settings::parse("\0\u{FFFD}=\nmode=klingon\nshortcut=\n===\n"), Settings::default());
        assert!(!Settings::parse("garbage\r\nmode = english\r\n").bangla);
    }

    #[test]
    fn files_are_replaced_whole() {
        let s = store("files");
        assert_eq!(s.settings(), None);
        assert_eq!(s.learned(), "");
        s.save_learned("one, rather long").unwrap();
        s.save_learned("two").unwrap();
        assert_eq!(s.learned(), "two");
        assert_eq!(fs::read_dir(&s.folder).unwrap().count(), 1);
        fs::write(s.folder.join(LEARNED), [0xFF, 0xFE, 0, b'\n']).unwrap();
        assert!(!s.learned().is_empty());
        fs::remove_dir_all(&s.folder).unwrap();
    }

    #[test]
    fn a_new_installation_takes_over_once() {
        let (old, new) = (store("downloaded"), store("installed"));
        new.take_over(&old);
        assert_eq!(new.settings(), None);
        old.save_learned("words").unwrap();
        old.save_settings(Settings { learning: false, ..Default::default() }).unwrap();
        new.take_over(&old);
        assert_eq!((new.learned().as_str(), new.settings().unwrap().learning), ("words", false));
        old.save_learned("other words").unwrap();
        new.take_over(&old);
        assert_eq!(new.learned(), "words");
        for store in [old, new] {
            fs::remove_dir_all(&store.folder).unwrap();
        }
    }

    /// In a private registry file, not the user's registry.
    #[test]
    fn start_entry() {
        let s = store("registry");
        fs::create_dir_all(&s.folder).unwrap();
        let hive: Vec<u16> = s.folder.join("hive").as_os_str().encode_wide().chain([0]).collect();
        let mut root = null_mut();
        assert_eq!(unsafe { RegLoadAppKeyW(hive.as_ptr(), &mut root, KEY_ALL_ACCESS, 0, 0) }, 0);
        let exe = Path::new(r"C:\My Tools\BanglaKeyboard.exe");
        assert!(!starts_with_windows(root, exe));
        start_with_windows(root, exe, true).unwrap();
        assert!(starts_with_windows(root, exe));
        assert!(!starts_with_windows(root, Path::new(r"D:\BanglaKeyboard.exe")));
        start_with_windows(root, exe, false).unwrap();
        assert!(!starts_with_windows(root, exe));
        unsafe { RegCloseKey(root) };
        let _ = fs::remove_dir_all(&s.folder);
    }
}
