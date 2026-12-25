use crate::decoder::{self, LM_WEIGHT};
use crate::model::{Context, Model};
use crate::text::{self, Token};
use crate::trie::NONE;
use crate::user::User;
use crate::{rules, units};
use std::collections::HashMap;

/// Longest roman word worth decoding; past this it is transliterated as is.
const MAX_INPUT: usize = 40;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Matches what was typed.
    Match,
    /// Starts with what was typed.
    Completion,
    /// Spelled exactly as the fixed phonetic scheme says.
    Literal,
}

#[derive(Clone, Debug)]
pub struct Suggestion {
    pub text: String,
    pub kind: Kind,
    /// Lower is better. Only meaningful within one list.
    pub cost: f32,
}

pub struct Engine {
    model: Model,
    user: User,
    /// Public so the evaluation tool can tune them.
    pub weights: Weights,
}

#[derive(Clone, Copy)]
pub struct Weights {
    /// Added to a word that is not in the lexicon.
    pub unknown: f32,
    /// Language-model cost assumed for the user's own words.
    pub own_word: f32,
    /// Added to every completion, and again per missing unit.
    pub completion: f32,
    pub per_missing: f32,
}

impl Default for Weights {
    fn default() -> Self {
        Weights { unknown: 4.0, own_word: 9.0, completion: 1.0, per_missing: 0.6 }
    }
}

impl Engine {
    /// `None` if the data is not a model this version understands.
    pub fn new(model: &[u8]) -> Option<Engine> {
        Some(Engine { model: Model::parse(model)?, user: User::default(), weights: Weights::default() })
    }

    pub fn model(&self) -> &Model {
        &self.model
    }

    /// Characters that extend the word being typed. Everything else ends it.
    pub fn is_word_char(c: char) -> bool {
        c.is_ascii_alphabetic() || c == '^' || c == '`'
    }

    /// Words for `typed`, best first, given the text to the left of it.
    ///
    /// The first entry is what space should commit; it is never a completion,
    /// so a finished word is never replaced by a longer one unasked.
    pub fn suggest(&self, before: &str, typed: &str, max: usize) -> Vec<Suggestion> {
        if typed.is_empty() || max == 0 {
            return Vec::new();
        }
        let literal = rules::transliterate(typed);
        let input: Vec<u8> = typed.bytes().filter(|&b| b.is_ascii_alphabetic() || b == b'^').collect();
        if input.is_empty() || input.len() > MAX_INPUT || !typed.chars().all(Self::is_word_char) {
            return vec![Suggestion { text: literal, kind: Kind::Literal, cost: 0.0 }];
        }
        let n = input.len();
        let ctx = self.model.context(before);
        let previous = last_word(before);
        let bonus = |w: &str| self.user.bonus(previous.as_deref(), typed, w);
        let matches = self.model.channel.matches(&input);
        let found = decoder::lexical(&self.model, &matches, n);

        let mut whole = Best::default();
        for (w, c) in found.words.iter().copied().chain(self.model.aliases(typed)) {
            let text = self.model.words.word_text(w);
            let cost = c + LM_WEIGHT * self.model.cost(ctx, w) - bonus(&text);
            whole.add(text, cost);
        }
        for &(stem, class, suffix, c) in &found.compounds {
            let s = &self.model.suffixes[class];
            let text = self.model.words.word_text(stem) + &s.trie.word_text(suffix);
            let lm = self.model.cost(ctx, stem) + s.cost[suffix as usize];
            whole.add(text.clone(), c + LM_WEIGHT * lm - bonus(&text));
        }
        for (w, c) in decoder::invent(&self.model, &matches, n, 4) {
            let text = units::detokenize(&w);
            whole.add(text.clone(), c + self.weights.unknown - bonus(&text));
        }

        let mut longer = Best::default();
        let missing = |k: u32| self.weights.completion + self.weights.per_missing * k as f32;
        let followers = self.model.followers(ctx, 3000);
        for (w, c, extra) in decoder::completions(&self.model, &found, &followers, 24) {
            if !self.model.is_hidden(w) {
                let text = self.model.words.word_text(w);
                let cost = c + LM_WEIGHT * self.model.cost(ctx, w) + missing(extra) - bonus(&text);
                longer.add(text, cost);
            }
        }
        for (text, word) in self.user.own_words() {
            let (full, begun) = self.model.channel.align(word, n, &matches);
            let lm = LM_WEIGHT * self.weights.own_word - bonus(text);
            if full < 12.0 {
                whole.add(text.to_string(), full + lm);
            } else if begun < 8.0 {
                longer.add(text.to_string(), begun + lm + missing(2));
            }
        }

        let mut whole = whole.into_sorted(Kind::Match);
        // Hopeless matches are noise, however few there are.
        if let Some(best) = whole.first().map(|s| s.cost) {
            whole.retain(|s| s.cost < best + 9.0);
        }
        let mut out = whole;
        let first = if out.is_empty() { None } else { Some(out.remove(0)) };
        out.extend(longer.into_sorted(Kind::Completion));
        out.sort_by(|a, b| a.cost.total_cmp(&b.cost));
        out.splice(0..0, first);
        let mut seen: Vec<String> = Vec::new();
        out.retain(|s| {
            let fresh = !seen.contains(&s.text);
            seen.push(s.text.clone());
            fresh
        });
        out.truncate(max);

        // The literal spelling is always reachable, but not instead of the best.
        match out.iter().position(|s| s.text == literal) {
            Some(i) => out[i].kind = Kind::Literal,
            None if max == 1 && !out.is_empty() => {}
            None => {
                let cost = out.last().map_or(0.0, |s| s.cost);
                out.truncate(max.saturating_sub(1));
                out.push(Suggestion { text: literal, kind: Kind::Literal, cost });
            }
        }
        out
    }

    /// Likely next words, before anything is typed.
    pub fn predict(&self, before: &str, max: usize) -> Vec<String> {
        let ctx = self.model.context(before);
        let mut out: Vec<String> = Vec::new();
        if let Some(previous) = last_word(before) {
            let own = self.user.followers(&previous);
            out.extend(own.iter().take(max.div_ceil(2)).map(|(w, _)| w.to_string()));
        }
        for (w, _) in self.model.followers(ctx, max * 3) {
            if out.len() >= max {
                break;
            }
            let text = self.model.words.word_text(w);
            if !self.model.is_hidden(w) && !out.contains(&text) {
                out.push(text);
            }
        }
        out.truncate(max);
        out
    }

    /// Whole text at once: the best word for every roman one, each judged by the
    /// words before it, and Bangla digits and punctuation. Text that is already
    /// Bangla stays as it is.
    pub fn convert(&self, text: &str) -> String {
        let mut out = String::with_capacity(text.len() * 3);
        let mut rest = text;
        while let Some(c) = rest.chars().next() {
            let end = rest.find(|c| !Self::is_word_char(c)).unwrap_or(rest.len());
            if end > 0 {
                let best = self.suggest(&out, &rest[..end], 1).swap_remove(0);
                out += &best.text;
                rest = &rest[end..];
                continue;
            }
            let previous = out.chars().next_back();
            if rules::is_dots(previous, c) {
                out.pop();
                out.push('.');
            }
            out.push(rules::punctuation(previous, c));
            rest = &rest[c.len_utf8()..];
        }
        out
    }

    /// Record that `word` was committed for `typed` after `before`.
    pub fn learn(&mut self, before: &str, typed: &str, word: &str) {
        let word = units::normalize(word);
        let Some(u) = units::tokenize(&word) else { return };
        let known = self.model.words.word_id(&word).is_some();
        self.user.learn(last_word(before).as_deref(), typed, &word, (!known).then_some(u));
    }

    pub fn forget(&mut self, word: &str) {
        self.user.forget(&units::normalize(word));
    }

    pub fn export_user(&self) -> String {
        self.user.export()
    }

    pub fn import_user(&mut self, data: &str) {
        let model = &self.model;
        self.user = User::import(data, |w| if model.words.word_id(w).is_some() { None } else { units::tokenize(w) });
    }

    pub fn context(&self, before: &str) -> Context {
        self.model.context(before)
    }

    pub fn knows(&self, word: &str) -> bool {
        self.model.words.word_id(&units::normalize(word)).is_some_and(|w| w != NONE)
    }
}

/// The word before the caret, if the sentence has one.
fn last_word(before: &str) -> Option<String> {
    let mut from = before.len().saturating_sub(120);
    while !before.is_char_boundary(from) {
        from += 1;
    }
    match text::tokens(&units::normalize(&before[from..])).last()? {
        Token::Word(w) => Some(w.to_string()),
        _ => None,
    }
}

/// Keeps the cheapest cost per text.
#[derive(Default)]
struct Best(HashMap<String, f32>);

impl Best {
    fn add(&mut self, text: String, cost: f32) {
        let c = self.0.entry(text).or_insert(cost);
        *c = c.min(cost);
    }

    fn into_sorted(self, kind: Kind) -> Vec<Suggestion> {
        let mut v: Vec<Suggestion> = self.0.into_iter().map(|(text, cost)| Suggestion { text, kind, cost }).collect();
        // Ties by text, so the order never depends on hashing.
        v.sort_by(|a, b| a.cost.total_cmp(&b.cost).then_with(|| a.text.cmp(&b.text)));
        v
    }
}
