//! The alphabet the engine thinks in.
//!
//! A Bangla word is split into *units*: letters, vowel signs, and the few
//! multi-codepoint clusters that are romanised as a whole (ক্ষ is "kkh", not
//! "k" + "sh"). Units are the trie labels, the symbols of the spelling model
//! and the symbols of the channel model.
//!
//! The inherent vowel is never written, so it is not a unit; the decoder
//! accounts for it when it leaves a consonant (see `decoder`).

use crate::text::is_bangla;

/// Unit texts. The index is the unit id, and is part of the model file format:
/// changing this table requires regenerating the model.
pub const UNITS: &[&str] = &[
    // 0..=10 independent vowels
    "অ",
    "আ",
    "ই",
    "ঈ",
    "উ",
    "ঊ",
    "ঋ",
    "এ",
    "ঐ",
    "ও",
    "ঔ",
    // 11..=20 vowel signs
    "া",
    "ি",
    "ী",
    "ু",
    "ূ",
    "ৃ",
    "ে",
    "ৈ",
    "ো",
    "ৌ",
    // 21..=55 consonants that carry an inherent vowel
    "ক",
    "খ",
    "গ",
    "ঘ",
    "ঙ",
    "চ",
    "ছ",
    "জ",
    "ঝ",
    "ঞ",
    "ট",
    "ঠ",
    "ড",
    "ঢ",
    "ণ",
    "ত",
    "থ",
    "দ",
    "ধ",
    "ন",
    "প",
    "ফ",
    "ব",
    "ভ",
    "ম",
    "য",
    "র",
    "ল",
    "শ",
    "ষ",
    "স",
    "হ",
    "\u{09DC}",
    "\u{09DD}",
    "\u{09DF}",
    // 56..=57 clusters pronounced as one sound
    "ক্ষ",
    "জ্ঞ",
    // 58..=59 phala forms, which also carry an inherent vowel
    "্য",
    "্ব",
    // 60 ya-phala after a visible ra (র‍্যাব)
    "\u{200D}্য",
    // 61 hasanta
    "্",
    // 62..=65 marks and khanda-ta
    "ৎ",
    "ং",
    "ঃ",
    "ঁ",
];

pub const UNIT_COUNT: usize = UNITS.len();
pub const YA_PHALA: u8 = 58;
pub const HASANTA: u8 = 61;
const FIRST_SIGN: u8 = 11;
const FIRST_CONSONANT: u8 = 21;
const LAST_CARRIER: u8 = 60;
const CHANDRABINDU: u8 = 65;

/// Consonants and phalas: units followed by an inherent vowel unless a vowel
/// sign or a hasanta comes next.
#[inline]
pub fn carries_inherent(u: u8) -> bool {
    (FIRST_CONSONANT..=LAST_CARRIER).contains(&u)
}

/// Units that attach to the preceding consonant and so suppress its inherent
/// vowel.
#[inline]
pub fn is_dependent(u: u8) -> bool {
    (FIRST_SIGN..FIRST_CONSONANT).contains(&u) || (58..=HASANTA).contains(&u)
}

/// Whether a word ending in this unit takes the vowel form of a suffix
/// (মা + র, but বোন + ের).
#[inline]
pub fn is_vowel_final(u: u8) -> bool {
    u < FIRST_CONSONANT || u == CHANDRABINDU
}

/// Put text in the form the model uses: single-codepoint ড় ঢ় য় ো ৌ, and no
/// stray joiners. ZWJ survives only where it is meaningful, before ya-phala.
///
/// It is also put there if ZWNJ stood in for it, an older habit, or if র্য
/// begins a word, where the reph that this spells without a joiner cannot be.
pub fn normalize(s: &str) -> String {
    let mut out: Vec<char> = Vec::with_capacity(s.len() / 3 + 1);
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        let last = out.last().copied();
        let next_is = |want: &str| chars.as_str().starts_with(want);
        match (last, c) {
            (Some('ড'), '\u{09BC}') => *out.last_mut().unwrap() = '\u{09DC}',
            (Some('ঢ'), '\u{09BC}') => *out.last_mut().unwrap() = '\u{09DD}',
            (Some('য'), '\u{09BC}') => *out.last_mut().unwrap() = '\u{09DF}',
            (Some('ব'), '\u{09BC}') => *out.last_mut().unwrap() = 'র',
            (Some('ে'), 'া') => *out.last_mut().unwrap() = 'ো',
            (Some('ে'), '\u{09D7}') => *out.last_mut().unwrap() = 'ৌ',
            (Some('র'), '\u{200C}') if next_is("্য") && !next_is("্য\u{09BC}") => out.push('\u{200D}'),
            (_, '\u{200C}') | (_, '\u{FEFF}') => {}
            (_, '\u{200D}') => {
                if last == Some('র') && next_is("্") {
                    out.push(c);
                }
            }
            (Some('র'), '্') if next_is("য") && !next_is("য\u{09BC}") => {
                if !out[..out.len() - 1].last().is_some_and(|&c| is_bangla(c)) {
                    out.push('\u{200D}');
                }
                out.push(c);
            }
            _ => out.push(c),
        }
    }
    out.into_iter().collect()
}

/// No word can: a reph is an r that closes the syllable before it.
pub fn starts_with_reph(word: &str) -> bool {
    word.starts_with("র্")
}

/// Split a normalised Bangla word into units; `None` if it contains anything
/// that is not Bangla or is not a well-formed word.
pub fn tokenize(word: &str) -> Option<Vec<u8>> {
    if starts_with_reph(word) {
        return None;
    }
    let mut out = Vec::with_capacity(word.len() / 3);
    let mut rest = word;
    while !rest.is_empty() {
        // Clusters are tried first; each is longer than any unit it starts with.
        let id = (56..=60u8).find(|&i| rest.starts_with(UNITS[i as usize])).or_else(|| {
            (0..UNIT_COUNT as u8).find(|&i| !(56..=60).contains(&i) && rest.starts_with(UNITS[i as usize]))
        })?;
        // Vowel signs, hasanta and phalas need a consonant to sit on. The one
        // exception is অ্যা / এ্যা, the usual spelling of the "a" in "app".
        if is_dependent(id) {
            let prev = *out.last()?;
            let on_vowel = id == 58 && (prev == 0 || prev == 7);
            if !(carries_inherent(prev) || on_vowel) {
                return None;
            }
        }
        out.push(id);
        rest = &rest[UNITS[id as usize].len()..];
    }
    if out.is_empty() || out[0] > 62 {
        return None;
    }
    Some(out)
}

pub fn detokenize(units: &[u8]) -> String {
    units.iter().map(|&u| UNITS[u as usize]).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips() {
        for w in ["আমি", "ক্ষমা", "বিজ্ঞান", "বিশ্ব", "র‍্যাব", "অ্যাপ", "হঠাৎ", "চাঁদ", "রাষ্ট্র", "সময়"]
        {
            let w = normalize(w);
            assert_eq!(detokenize(&tokenize(&w).expect(&w)), w);
        }
    }

    #[test]
    fn normalizes_decomposed_letters() {
        assert_eq!(normalize("সময\u{09BC}"), "সম\u{09DF}");
        assert_eq!(normalize("ব\u{09C7}\u{09BE}ন"), "বোন");
        assert_eq!(normalize("ক\u{200D}খ\u{200C}"), "কখ");
    }

    #[test]
    fn tells_ya_phala_from_reph() {
        // With ZWNJ for ZWJ, and at the start of a word with nothing at all.
        for s in ["র\u{200C}্যাব", "র্যাব", "র\u{200D}্যাব", "ব\u{09BC}্যাব"] {
            assert_eq!(normalize(s), "র\u{200D}্যাব");
            assert_eq!(normalize(&format!("এ,{s} ৫{s}")), "এ,র\u{200D}্যাব ৫র\u{200D}্যাব");
        }
        assert_eq!(normalize("ইন্টার\u{200C}্যাক্ট"), "ইন্টার\u{200D}্যাক্ট");
        // A reph where one can be, another letter, and a conjunct without joiner.
        for s in ["সূর্য", "কার্যালয়", "আর্ট", "গ্র্যান্ড", "র্ক"]
        {
            assert_eq!(normalize(s), s.replace("য\u{09BC}", "\u{09DF}"));
        }
        assert_eq!(normalize("র্য\u{09BC}"), "র্\u{09DF}");
        assert_eq!(normalize("র\u{200C}্ক"), "র্ক");
    }

    #[test]
    fn rejects_malformed() {
        for w in ["", "ািক", "abc", "কাা", "আি", "ং", "র্ক", "র্যাব"] {
            assert!(tokenize(w).is_none(), "{w}");
        }
    }
}
