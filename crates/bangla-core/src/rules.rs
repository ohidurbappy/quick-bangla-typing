//! The fixed phonetic scheme: one roman spelling, one result, no dictionary.
//!
//! It is what lets a user write *any* word, so its output is always offered.
//! The key choices follow the convention Bangla typists already know
//! (`T`=ট, `t`=ত, `N`=ণ, `Sh`=ষ, `rri`=ঋ, `ng`=ং, `^`=ঁ, `` ` `` breaks a conjunct).

enum Kind {
    /// independent form, sign form ("" = the inherent vowel)
    Vowel(&'static str, &'static str),
    Consonant(&'static str),
    Mark(&'static str),
    Break,
}
use Kind::*;

/// Longest key wins, so order does not matter.
const RULES: &[(&str, Kind)] = &[
    ("o", Vowel("অ", "")),
    ("a", Vowel("আ", "া")),
    ("A", Vowel("আ", "া")),
    ("i", Vowel("ই", "ি")),
    ("I", Vowel("ঈ", "ী")),
    ("ee", Vowel("ঈ", "ী")),
    ("u", Vowel("উ", "ু")),
    ("oo", Vowel("উ", "ু")),
    ("U", Vowel("ঊ", "ূ")),
    ("rri", Vowel("ঋ", "ৃ")),
    ("e", Vowel("এ", "ে")),
    ("E", Vowel("এ", "ে")),
    ("OI", Vowel("ঐ", "ৈ")),
    ("O", Vowel("ও", "ো")),
    ("OU", Vowel("ঔ", "ৌ")),
    ("k", Consonant("ক")),
    ("q", Consonant("ক")),
    ("kh", Consonant("খ")),
    ("g", Consonant("গ")),
    ("gh", Consonant("ঘ")),
    ("Ng", Consonant("ঙ")),
    ("c", Consonant("চ")),
    ("ch", Consonant("ছ")),
    ("j", Consonant("জ")),
    ("jh", Consonant("ঝ")),
    ("NG", Consonant("ঞ")),
    ("T", Consonant("ট")),
    ("Th", Consonant("ঠ")),
    ("D", Consonant("ড")),
    ("Dh", Consonant("ঢ")),
    ("N", Consonant("ণ")),
    ("t", Consonant("ত")),
    ("th", Consonant("থ")),
    ("d", Consonant("দ")),
    ("dh", Consonant("ধ")),
    ("n", Consonant("ন")),
    ("p", Consonant("প")),
    ("ph", Consonant("ফ")),
    ("f", Consonant("ফ")),
    ("b", Consonant("ব")),
    ("bh", Consonant("ভ")),
    ("v", Consonant("ভ")),
    ("m", Consonant("ম")),
    ("z", Consonant("য")),
    ("r", Consonant("র")),
    ("l", Consonant("ল")),
    ("sh", Consonant("শ")),
    ("S", Consonant("শ")),
    ("Sh", Consonant("ষ")),
    ("s", Consonant("স")),
    ("h", Consonant("হ")),
    ("R", Consonant("\u{09DC}")),
    ("Rh", Consonant("\u{09DD}")),
    ("y", Consonant("\u{09DF}")),
    ("x", Consonant("ক্স")),
    ("kkh", Consonant("ক্ষ")),
    ("kSh", Consonant("ক্ষ")),
    ("gg", Consonant("জ্ঞ")),
    ("ng", Mark("ং")),
    (":", Mark("ঃ")),
    ("^", Mark("ঁ")),
    ("t``", Mark("ৎ")),
    ("`", Break),
];

/// Conjuncts formed without being asked for: first member, then every
/// consonant that joins it. Anything else stays apart, as in আমরা, not আম্রা.
const JOINS: &[(&str, &str)] = &[
    ("ক", "কটতলসষ"),
    ("গ", "গধনম"),
    ("ঙ", "কখগঘ"),
    ("চ", "চছ"),
    ("জ", "জঝঞ"),
    ("ঞ", "চছজঝ"),
    ("ট", "ট"),
    ("ড", "ড"),
    ("ণ", "টঠডঢণ"),
    ("ত", "তথন"),
    ("দ", "দধভ"),
    ("ন", "তথদধনটডস"),
    ("প", "পতটলস"),
    ("ফ", "ফলট"),
    ("ব", "বদধজল"),
    ("ম", "পফবভম"),
    ("ল", "লকগপটড"),
    ("শ", "চছনল"),
    ("ষ", "টঠণকপফ"),
    ("স", "কখটতথনপফমল"),
    ("হ", "নমণল"),
];

fn joins(prev: &str, next: &str) -> bool {
    let prev = prev.chars().next_back().unwrap_or(' ');
    let next = next.chars().next().unwrap_or(' ');
    JOINS.iter().any(|(p, n)| p.starts_with(prev) && n.contains(next))
}

/// Transliterate one roman word. Characters outside the scheme pass through.
pub fn transliterate(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 3);
    // The consonant most recently written with no vowel after it.
    let mut open: Option<&'static str> = None;
    let mut after_vowel = false;
    let mut rest = input;
    while let Some(c) = rest.chars().next() {
        let hit = RULES.iter().filter(|(k, _)| rest.starts_with(k)).max_by_key(|(k, _)| k.len()).or_else(|| {
            // Capitals with no meaning of their own are just capitals.
            let lower = c.to_ascii_lowercase();
            RULES.iter().find(|(k, _)| c.is_ascii_uppercase() && k.len() == 1 && k.starts_with(lower))
        });
        let Some((key, kind)) = hit else {
            if c == 'w' || c == 'W' {
                // ba-phala after a consonant (bishwo), otherwise a glide (wadud)
                if open.is_some() {
                    out.push_str("্ব");
                    open = Some("ব");
                } else {
                    out.push('ও');
                    open = None;
                    after_vowel = true;
                }
            } else {
                out.push(match c {
                    '0'..='9' => bangla_digit(c),
                    _ => c,
                });
                open = None;
                after_vowel = false;
            }
            rest = &rest[c.len_utf8()..];
            continue;
        };
        match kind {
            Vowel(full, sign) => {
                if out.ends_with('্') {
                    // "rr" turned out to be a double r, not a reph: hurra
                    out.push('র');
                }
                out.push_str(if open.is_some() {
                    sign
                } else if *key == "o" && after_vowel {
                    "ও"
                } else {
                    full
                });
                open = None;
                after_vowel = true;
            }
            Consonant(text) => {
                match (open, *key) {
                    // No word begins with a reph: ryab is র‍্যাব.
                    (Some("র"), "y") if out == "র" => out.push_str("\u{200D}্য"),
                    (Some(_), "y") => out.push_str(if out.ends_with('্') { "য" } else { "্য" }),
                    // Reph is spelled "rr"; a plain r before a consonant stays whole.
                    (Some("র"), "r") => out.push('্'),
                    (Some(p), "r") if p != "র" && !matches!(p, "ম" | "ন" | "ল" | "\u{09DF}") => {
                        out.push_str("্র")
                    }
                    (Some(p), _) => {
                        if joins(p, text) && !out.ends_with('্') {
                            out.push('্');
                        }
                        out.push_str(text)
                    }
                    (None, _) => out.push_str(text),
                }
                open = Some(text);
                after_vowel = false;
            }
            Mark(text) => {
                out.push_str(text);
                open = None;
                after_vowel = false;
            }
            Break => {
                open = None;
                after_vowel = false;
            }
        }
        rest = &rest[key.len()..];
    }
    while out.ends_with('্') {
        out.pop();
    }
    out
}

pub fn bangla_digit(c: char) -> char {
    char::from_u32('০' as u32 + (c as u32 - '0' as u32)).unwrap_or(c)
}

/// Whether typing `c` after `prev` makes a row of dots. The caller should then
/// replace the danda in `prev` by a full stop as well.
pub fn is_dots(prev: Option<char>, c: char) -> bool {
    prev == Some('।') && c == '.'
}

/// What a punctuation key types in Bangla mode. `prev` is the character already
/// before the caret; it keeps 3.5 from turning into a danda.
///
/// A second full stop shows that the first was the start of "...", but by then
/// that is a danda: see `is_dots`.
pub fn punctuation(prev: Option<char>, c: char) -> char {
    match c {
        '0'..='9' => bangla_digit(c),
        '.' => match prev {
            Some(p) if p.is_ascii_digit() || ('০'..='৯').contains(&p) || matches!(p, '.' | '।') => '.',
            _ => '।',
        },
        '$' => '৳',
        _ => c,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::normalize;

    #[test]
    fn everyday_words() {
        for (r, b) in [
            ("ami", "আমি"),
            ("tumi", "তুমি"),
            ("bangla", "বাংলা"),
            ("amar", "আমার"),
            ("amra", "আমরা"),
            ("kemon", "কেমন"),
            ("achO", "আছো"),
            ("bhalObasha", "ভালোবাশা"),
            ("prem", "প্রেম"),
            ("Taka", "টাকা"),
            ("rakkhos", "রাক্ষস"),
            ("biggan", "বিজ্ঞান"),
            ("krriShi", "কৃষি"),
            ("onno", "অন্ন"),
            ("bidyut", "বিদ্যুত"),
            ("dhormo", "ধরম"),
            ("dhorrmo", "ধর্ম"),
            ("ca^d", "চাঁদ"),
            ("hoThat``", "হঠাৎ"),
            ("bishwo", "বিশ্ব"),
            ("rasTrO", "রাস্ট্রো"),
            ("hurra", "হুর্রা"),
            ("boi", "বই"),
            ("bhai", "ভাই"),
            ("jao", "জাও"),
            ("somoy", "সময়"),
            ("Kamal", "কামাল"),
            ("ak`kar", "আককার"),
            ("ryab", "র\u{200D}্যাব"),
            ("surryO", "সুর্যো"),
        ] {
            assert_eq!(transliterate(r), normalize(b), "{r}");
        }
    }

    #[test]
    fn punctuation_keys() {
        assert_eq!(punctuation(Some('ি'), '.'), '।');
        assert_eq!(punctuation(Some('৩'), '.'), '.');
        assert_eq!(punctuation(Some('।'), '.'), '.');
        assert!(is_dots(Some('।'), '.') && !is_dots(Some('.'), '.') && !is_dots(Some('।'), ','));
        assert_eq!(punctuation(None, '7'), '৭');
        assert_eq!(punctuation(None, '?'), '?');
    }
}
