//! Turns key presses into Bangla. No Win32 here: a key goes in, and what to do
//! about it comes out.
//!
//! The letters of a word are in the text from the moment they are typed, and
//! `roman` is what was put there. The word that is chosen replaces them.

use bangla_core::rules::{is_dots, punctuation};
use bangla_core::text::is_bangla;
use bangla_core::{Engine, Kind, Suggestion};

const CANDIDATES: usize = 7;
const PREDICTIONS: usize = 4;
/// Longer than any word; more letters are a cat on the keyboard.
const MAX_ROMAN: usize = 60;
/// Enough for the engine, which looks two words back.
const MAX_BEFORE: usize = 80;

/// Stands for text we did not see. The engine takes an empty string for the
/// start of a sentence, and a foreign word for no information.
const UNKNOWN: &str = "x ";

/// Written before anything is deleted. Address bars and search boxes complete
/// what is typed and leave the rest selected, so the first Backspace would only
/// remove that. This letter overwrites it. A letter, because whatever took the
/// others takes this one too, and it ends no word that an app might correct.
const OVERWRITE: &str = "q";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// Types this character.
    Char(char),
    Space,
    Enter,
    Tab,
    Escape,
    Backspace,
    Up,
    Down,
    /// Ctrl, Alt or Win itself.
    Modifier,
    /// A character another program injected as text, not a key.
    Injected(char),
    /// Cannot change the text or the caret: Shift, volume, Print Screen.
    Neutral,
    /// Anything else: arrows, Delete, function keys, dead keys.
    Other,
}

#[derive(Clone, Copy, Debug)]
pub struct KeyDown {
    /// Identifies the key, to pair its release with its press.
    pub code: u16,
    pub key: Key,
    /// Ctrl, Alt or Win is held.
    pub chord: bool,
    /// This is the shortcut that switches between Bangla and English.
    pub toggle: bool,
    /// The app has seen this key go down and not up: an auto-repeat.
    pub already_down: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Out {
    Text(String),
    Backspace,
    /// The key being handled, pressed and released.
    Key,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Reaction {
    pub swallow: bool,
    /// To be sent before the key is let through.
    pub send: Vec<Out>,
    pub learned: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum View {
    #[default]
    Hidden,
    Word {
        roman: String,
        items: Vec<Item>,
        selected: usize,
    },
    /// Guesses at the next word.
    Next(Vec<String>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub text: String,
    pub completion: bool,
}

pub struct Composer {
    on: bool,
    pub learning: bool,
    /// The word being typed, as it stands left of the caret. Empty when there is
    /// none.
    roman: String,
    /// Suggestions for `roman`, once somebody needed them.
    list: Option<Vec<Suggestion>>,
    selected: usize,
    /// Text known to be left of the caret, after `UNKNOWN`.
    before: String,
    predicting: bool,
    /// The focus is in a password field.
    protected: bool,
    /// Keys whose press was withheld from the app.
    swallowed: Vec<u16>,
    /// The key that switched modes, until it is released.
    toggle_key: Option<u16>,
    version: u32,
    epoch: u32,
}

impl Composer {
    pub fn new(on: bool, learning: bool) -> Self {
        Composer {
            on,
            learning,
            roman: String::new(),
            list: None,
            selected: 0,
            before: UNKNOWN.to_string(),
            predicting: false,
            protected: false,
            swallowed: Vec::new(),
            toggle_key: None,
            version: 0,
            epoch: 0,
        }
    }

    pub fn is_on(&self) -> bool {
        self.on
    }

    /// Changes whenever `view` would.
    pub fn version(&self) -> u32 {
        self.version
    }

    /// Changes whenever the caret may have moved to another field.
    pub fn epoch(&self) -> u32 {
        self.epoch
    }

    /// Whether moving the caret with the mouse would matter.
    pub fn has_context(&self) -> bool {
        self.protected || self.predicting || !self.roman.is_empty() || self.before.len() > UNKNOWN.len()
    }

    pub fn is_composing(&self) -> bool {
        !self.roman.is_empty()
    }

    pub fn view(&mut self, engine: &Engine) -> View {
        if !self.roman.is_empty() {
            let selected = self.selected;
            let items = self
                .candidates(engine)
                .iter()
                .map(|s| Item { text: s.text.clone(), completion: s.kind == Kind::Completion })
                .collect();
            View::Word { roman: self.roman.clone(), items, selected }
        } else if self.predicting {
            match engine.predict(&self.before, PREDICTIONS) {
                words if words.is_empty() => View::Hidden,
                words => View::Next(words),
            }
        } else {
            View::Hidden
        }
    }

    /// Whether to swallow the release of a key.
    pub fn key_up(&mut self, code: u16) -> bool {
        if self.toggle_key == Some(code) {
            self.toggle_key = None;
        }
        let i = self.swallowed.iter().position(|&c| c == code);
        i.map(|i| self.swallowed.swap_remove(i)).is_some()
    }

    pub fn key_down(&mut self, k: KeyDown, engine: &mut Engine) -> Reaction {
        let reaction = self.decide(k, engine);
        self.swallowed.retain(|&c| c != k.code);
        if reaction.swallow {
            self.swallowed.push(k.code);
        }
        reaction
    }

    fn decide(&mut self, k: KeyDown, engine: &mut Engine) -> Reaction {
        if self.toggle_key == Some(k.code) {
            return Reaction { swallow: true, ..Default::default() };
        }
        if k.toggle && !k.already_down {
            self.toggle_key = Some(k.code);
            return Reaction { swallow: true, ..self.set_on(!self.on, engine) };
        }
        if !self.on || k.key == Key::Neutral {
            return Reaction::default();
        }
        if k.key == Key::Modifier {
            // Before Ctrl+S or Alt+Tab, the word belongs in the text.
            return self.commit(engine);
        }
        if k.chord {
            let reaction = self.commit(engine);
            self.reset();
            return reaction;
        }
        if self.protected {
            self.passed(k.key);
            return Reaction::default();
        }
        if self.predicting {
            self.predicting = false;
            self.version += 1;
        }
        if k.already_down || matches!(k.key, Key::Injected(_)) {
            let reaction = self.commit(engine);
            self.passed(k.key);
            return reaction;
        }
        if self.roman.is_empty() {
            self.idle_key(k.key)
        } else {
            self.word_key(k.key, engine)
        }
    }

    /// A key while no word is being typed.
    fn idle_key(&mut self, key: Key) -> Reaction {
        match key {
            Key::Char(c) if Engine::is_word_char(c) => Reaction { swallow: true, ..self.add(c) },
            Key::Char(c) if is_dots(self.last_char(), c) => {
                self.before.pop();
                self.remember("..");
                Reaction { swallow: true, send: vec![Out::Backspace, Out::Text("..".into())], learned: false }
            }
            Key::Char(c) if self.localize(c) != c => {
                let c = self.localize(c);
                self.remember(c.encode_utf8(&mut [0; 4]));
                Reaction { swallow: true, send: vec![Out::Text(c.into())], learned: false }
            }
            _ => {
                self.passed(key);
                Reaction::default()
            }
        }
    }

    /// A key while a word is being typed.
    fn word_key(&mut self, key: Key, engine: &mut Engine) -> Reaction {
        let mut reaction = match key {
            Key::Char(c) if Engine::is_word_char(c) => self.add(c),
            Key::Backspace => {
                let old = self.roman.clone();
                self.edit(|roman| {
                    roman.pop();
                });
                Reaction { send: replace(&old, &self.roman), ..Default::default() }
            }
            Key::Up | Key::Down => {
                let n = self.candidates(engine).len();
                self.selected = (self.selected + if key == Key::Down { 1 } else { n - 1 }) % n;
                self.version += 1;
                Reaction::default()
            }
            Key::Tab => self.commit(engine),
            Key::Escape => {
                self.release();
                Reaction::default()
            }
            Key::Char(c) => match c.to_digit(10).map(|d| d as usize) {
                Some(d) if (1..=self.candidates(engine).len()).contains(&d) => {
                    self.selected = d - 1;
                    self.commit(engine)
                }
                _ => {
                    let mut reaction = self.commit(engine);
                    let local = self.localize(c);
                    self.remember(local.encode_utf8(&mut [0; 4]));
                    reaction.send.push(if local == c { Out::Key } else { Out::Text(local.into()) });
                    reaction
                }
            },
            _ => {
                let mut reaction = self.commit(engine);
                self.passed(key);
                reaction.send.push(Out::Key);
                reaction
            }
        };
        reaction.swallow = true;
        reaction
    }

    /// The app gets this key itself: keep track of what it did to the text.
    fn passed(&mut self, key: Key) {
        match key {
            Key::Char(c) | Key::Injected(c) => self.remember(c.encode_utf8(&mut [0; 4])),
            Key::Space => {
                let after_word = self.last_char().is_some_and(is_bangla);
                self.remember(" ");
                if after_word {
                    self.predicting = true;
                    self.version += 1;
                }
            }
            Key::Enter => {
                self.remember("\n");
                // It may have submitted a form and moved on.
                self.protected = false;
                self.epoch += 1;
            }
            Key::Backspace => {
                if self.before.len() > UNKNOWN.len() {
                    self.before.pop();
                }
            }
            _ => self.reset(),
        }
    }

    /// A click on entry `index` of the view that had `version`.
    pub fn pick(&mut self, version: u32, index: usize, engine: &mut Engine) -> Reaction {
        if version != self.version {
            return Reaction::default();
        }
        match self.view(engine) {
            View::Word { items, .. } if index < items.len() => {
                self.selected = index;
                self.commit(engine)
            }
            View::Next(words) if index < words.len() => {
                let word = &words[index];
                if self.learning {
                    engine.learn(&self.before, "", word);
                }
                let text = format!("{word} ");
                self.remember(&text);
                self.version += 1;
                Reaction { swallow: false, send: vec![Out::Text(text)], learned: self.learning }
            }
            _ => Reaction::default(),
        }
    }

    /// Switch between Bangla and English, finishing the word being typed.
    pub fn set_on(&mut self, on: bool, engine: &mut Engine) -> Reaction {
        let reaction = self.commit(engine);
        self.on = on;
        self.reset();
        reaction
    }

    /// The caret went somewhere unknown. The letters of a word being typed stay
    /// as they are: there is no telling what a Backspace would delete now.
    pub fn reset(&mut self) {
        self.edit(String::clear);
        self.predicting = false;
        self.protected = false;
        self.before.truncate(UNKNOWN.len());
        self.epoch += 1;
    }

    /// The app took the letters to another field, which it opened for them.
    pub fn follow(&mut self) {
        self.epoch += 1;
        self.version += 1;
    }

    /// Whatever is held down now will be released where we cannot see it.
    pub fn release_all_keys(&mut self) {
        self.swallowed.clear();
        self.toggle_key = None;
        self.reset();
    }

    /// The caret is in a password field: stay out. It has the letters already.
    pub fn protect(&mut self) {
        self.reset();
        self.protected = true;
    }

    /// Forget the predictions if they are still up.
    pub fn stop_predicting(&mut self) {
        if self.predicting {
            self.predicting = false;
            self.version += 1;
        }
    }

    /// Another letter of the word, for the text too.
    fn add(&mut self, c: char) -> Reaction {
        if self.roman.len() >= MAX_ROMAN {
            return Reaction::default();
        }
        self.edit(|roman| roman.push(c));
        Reaction { send: vec![Out::Text(c.into())], ..Default::default() }
    }

    /// Put the highlighted candidate in the place of the letters, if a word is
    /// being typed.
    fn commit(&mut self, engine: &mut Engine) -> Reaction {
        self.stop_predicting();
        if self.roman.is_empty() {
            return Reaction::default();
        }
        let selected = self.selected;
        let word = self.candidates(engine)[selected].text.clone();
        if self.learning {
            engine.learn(&self.before, &self.roman, &word);
        }
        let send = replace(&self.roman, &word);
        self.edit(String::clear);
        self.remember(&word);
        Reaction { swallow: false, send, learned: self.learning }
    }

    /// Leave the roman letters as they are.
    fn release(&mut self) {
        let roman = std::mem::take(&mut self.roman);
        self.edit(String::clear);
        self.remember(&roman);
    }

    fn edit(&mut self, change: impl FnOnce(&mut String)) {
        change(&mut self.roman);
        self.list = None;
        self.selected = 0;
        self.version += 1;
    }

    /// Never empty while a word is being typed: the literal spelling is there.
    fn candidates(&mut self, engine: &Engine) -> &[Suggestion] {
        self.list.get_or_insert_with(|| engine.suggest(&self.before, &self.roman, CANDIDATES))
    }

    fn localize(&self, c: char) -> char {
        punctuation(self.last_char(), c)
    }

    fn last_char(&self) -> Option<char> {
        self.before[UNKNOWN.len()..].chars().next_back()
    }

    fn remember(&mut self, text: &str) {
        self.before.push_str(text);
        let known = self.before[UNKNOWN.len()..].chars().count();
        if known > 2 * MAX_BEFORE {
            let tail: String = self.before[UNKNOWN.len()..].chars().skip(known - MAX_BEFORE).collect();
            self.before = format!("{UNKNOWN}{tail}");
        }
    }
}

/// What turns `old`, left of the caret, into `new`.
fn replace(old: &str, new: &str) -> Vec<Out> {
    let same: usize = old.chars().zip(new.chars()).take_while(|(a, b)| a == b).map(|(c, _)| c.len_utf8()).sum();
    let mut send = Vec::new();
    if same < old.len() {
        send.push(Out::Text(OVERWRITE.into()));
        send.extend(old[same..].chars().chain(OVERWRITE.chars()).map(|_| Out::Backspace));
    }
    if same < new.len() {
        send.push(Out::Text(new[same..].into()));
    }
    send
}

#[cfg(test)]
mod tests;
