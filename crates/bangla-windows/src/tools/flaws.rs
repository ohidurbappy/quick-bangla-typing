//! What "Fix text" shows: the changes that `clean` proposes, with those that
//! look the same made into one row, which is ticked or not.

use bangla_core::clean::{Edit, Why};
use std::collections::HashMap;

/// Changes that are decided together.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub key: Key,
    /// Where one of them is, if `key` alone does not tell.
    pub example: String,
    pub edits: Vec<Edit>,
}

/// What the user sees of a change, and what a decision about it holds for.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Key {
    pub sure: bool,
    pub why: Why,
    pub from: String,
    pub to: String,
}

/// The sure ones first, then by reason, then the most frequent.
pub fn rows(text: &str, edits: Vec<Edit>) -> Vec<Row> {
    let mut rows: Vec<Row> = Vec::new();
    let mut known: HashMap<Key, usize> = HashMap::new();
    for edit in edits {
        let (key, example) = describe(text, &edit);
        let at = *known.entry(key.clone()).or_insert(rows.len());
        if at == rows.len() {
            rows.push(Row { key, example, edits: Vec::new() });
        }
        rows[at].edits.push(edit);
    }
    rows.sort_by_key(|r| (!r.key.sure, r.key.why as u8, std::cmp::Reverse(r.edits.len())));
    rows
}

fn describe(text: &str, edit: &Edit) -> (Key, String) {
    let from = &text[edit.start..edit.end];
    let (before, after) = (before(text, edit.start), after(text, edit.end));
    let whole = |middle: &str| format!("{before}{middle}{after}");
    let key = |from: String, to: String| Key { sure: edit.sure, why: edit.why, from, to };
    match edit.why {
        Why::Letter if !edit.to.is_empty() => (key(from.into(), edit.to.clone()), String::new()),
        Why::Danda => (key(from.into(), edit.to.clone()), place(text, edit)),
        Why::Invisible if from.contains(is_hidden) => {
            let to = match names(&edit.to) {
                names if names.is_empty() => "(removed)".to_string(),
                names => names,
            };
            (key(names(from), to), whole(&edit.to))
        }
        _ => (key(whole(from), whole(&edit.to)), String::new()),
    }
}

/// The rest of the word on both sides, as far as anyone would read it.
fn before(text: &str, at: usize) -> &str {
    let start = text[..at].char_indices().rev().take(40).take_while(|&(_, c)| in_word(c)).last();
    &text[start.map_or(at, |(i, _)| i)..at]
}

fn after(text: &str, at: usize) -> &str {
    let end = text[at..].char_indices().take(40).take_while(|&(_, c)| in_word(c)).last();
    &text[at..end.map_or(at, |(i, c)| at + i + c.len_utf8())]
}

fn in_word(c: char) -> bool {
    // Rust does not count hasanta and nukta as parts of a word.
    c.is_alphabetic() || matches!(c, '\u{0981}'..='\u{09E3}' | '\u{09F0}' | '\u{09F1}' | '\u{200C}' | '\u{200D}')
}

/// A few whole words around a change, on one line.
fn place(text: &str, edit: &Edit) -> String {
    let start = text[..edit.start].char_indices().rev().take(16).last().map_or(edit.start, |(i, _)| i);
    let end = text[edit.end..].char_indices().nth(12).map_or(text.len(), |(i, _)| edit.end + i);
    let (mut left, mut right) = (&text[start..edit.start], &text[edit.end..end]);
    if start > 0 {
        // Unless nothing would be left.
        let rest = left.split_once(char::is_whitespace).map(|(_, rest)| rest);
        left = rest.filter(|rest| !rest.trim().is_empty()).unwrap_or(left);
    }
    if end < text.len() {
        right = right.rsplit_once(char::is_whitespace).map_or(right, |(rest, _)| rest);
    }
    let all = format!("{left}{}{right}", &text[edit.start..edit.end]);
    all.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn is_hidden(c: char) -> bool {
    c.is_control()
        || c.is_whitespace()
        || matches!(c, '\u{AD}' | '\u{61C}' | '\u{180E}' | '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}')
        || matches!(c, '\u{2060}'..='\u{206F}' | '\u{FEFF}' | '\u{FFF9}'..='\u{FFFB}')
}

fn names(text: &str) -> String {
    let name = |c| match c {
        ' ' => "space".to_string(),
        '\u{A0}' => "no-break space".to_string(),
        '\u{AD}' => "invisible hyphen".to_string(),
        '\u{200B}' => "zero-width space".to_string(),
        '\u{200C}' => "invisible separator (ZWNJ)".to_string(),
        '\u{200D}' => "invisible joiner (ZWJ)".to_string(),
        '\u{FEFF}' => "byte order mark (BOM)".to_string(),
        c => format!("invisible character U+{:04X}", c as u32),
    };
    text.chars().filter(|&c| is_hidden(c)).map(name).collect::<Vec<_>>().join(", ")
}

pub fn reason(why: Why) -> &'static str {
    match why {
        Why::Letter => "Letter stored in two pieces",
        Why::Invisible => "Invisible character",
        Why::Sign => "Wrong vowel sign",
        Why::KhandaTa => "ত্ in place of ৎ",
        Why::Visarga => "Colon in place of ঃ",
        Why::Danda => "Another character in place of ।",
    }
}

/// Part of a text, in UTF-16 units, and what to put there.
#[derive(Debug, PartialEq, Eq)]
pub struct Change {
    pub start: usize,
    pub end: usize,
    pub to: String,
}

/// All `edits` as one change, so that one undo takes them back.
pub fn join(text: &str, mut edits: Vec<Edit>) -> Option<Change> {
    edits.sort_by_key(|e| e.start);
    let (first, last) = (edits.first()?.start, edits.last()?.end);
    let mut to = String::new();
    let mut at = first;
    for edit in &edits {
        to += &text[at..edit.start];
        to += &edit.to;
        at = edit.end;
    }
    let units = |part: &str| part.encode_utf16().count();
    let start = units(&text[..first]);
    Some(Change { start, end: start + units(&text[first..last]), to })
}

/// What the declined `rows` look like after the edits in `made`, which can be in
/// the same words. `now` is the text with these made.
pub fn carry(rows: &[Row], mut made: Vec<Edit>, now: &str) -> Vec<Key> {
    made.sort_by_key(|e| e.start);
    let mut moved = 0;
    let moved: Vec<isize> = made
        .iter()
        .map(|e| {
            moved += e.to.len() as isize - (e.end - e.start) as isize;
            moved
        })
        .collect();
    let shift = |edit: &Edit| {
        let before = made.partition_point(|m| m.end <= edit.start);
        let by = if before > 0 { moved[before - 1] } else { 0 };
        let place = |at: usize| at.checked_add_signed(by).unwrap_or(0);
        Edit { start: place(edit.start), end: place(edit.end), ..edit.clone() }
    };
    rows.iter().flat_map(|r| &r.edits).map(|e| describe(now, &shift(e)).0).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use bangla_core::clean;

    fn found(text: &str) -> Vec<Row> {
        rows(text, clean::find(text, &|w| ["দুঃখ", "হঠাৎ"].contains(&w)))
    }

    fn fixed(text: &str, rows: Vec<Row>) -> String {
        let change = join(text, rows.into_iter().flat_map(|r| r.edits).collect()).unwrap();
        let units: Vec<u16> = text.encode_utf16().collect();
        let part = |units: &[u16]| String::from_utf16(units).unwrap();
        part(&units[..change.start]) + &change.to + &part(&units[change.end..])
    }

    #[test]
    fn the_same_change_is_one_row() {
        let text = "😀 বড\u{9BC} ছোট, বড\u{9BC} দু:খ হঠাত্\r\nআমি\u{200B} ভালো |";
        let rows = found(text);
        let seen: Vec<_> =
            rows.iter().map(|r| (r.key.sure, r.key.why, &*r.key.from, &*r.key.to, r.edits.len())).collect();
        assert_eq!(seen[0], (true, Why::Letter, "ড\u{9BC}", "\u{9DC}", 2));
        assert!(seen.contains(&(true, Why::Invisible, "zero-width space", "(removed)", 1)), "{seen:?}");
        assert!(seen.contains(&(false, Why::Visarga, "দু:খ", "দুঃখ", 1)), "{seen:?}");
        assert!(seen.contains(&(false, Why::Danda, "|", "।", 1)), "{seen:?}");
        assert!(rows.iter().any(|r| r.key.why == Why::KhandaTa && r.key.to == "হঠাৎ"), "{seen:?}");
        let danda = rows.iter().find(|r| r.key.why == Why::Danda).unwrap();
        assert!(danda.example.ends_with("ভালো |") && !danda.example.contains('\n'), "{danda:?}");
        assert_eq!(fixed(text, rows), "😀 ব\u{9DC} ছোট, ব\u{9DC} দুঃখ হঠাৎ\r\nআমি ভালো ।");
    }

    #[test]
    fn some_rows_only() {
        let text = "দু:খ বড\u{9BC} দু:খ";
        let sure: Vec<Row> = found(text).into_iter().filter(|r| r.key.sure).collect();
        assert_eq!(fixed(text, sure), "দু:খ ব\u{9DC} দু:খ");
        assert_eq!(join(text, Vec::new()), None);
    }

    #[test]
    fn says_what_is_removed_and_where() {
        // One nukta too many
        let row = &found("ব\u{9DC}\u{9BC}")[0];
        assert_eq!((&*row.key.from, &*row.key.to), ("ব\u{9DC}\u{9BC}", "ব\u{9DC}"));
        let row = &found("আমার বাবা একজন মুক্তিযোদ্ধাদের |\r\nআমি যাই না কেন")[0];
        assert!(row.example.starts_with("মুক্তিযোদ্ধাদের |"), "{row:?}");
    }

    #[test]
    fn examples_are_short() {
        let text = format!("{} শেষ| {}", "কথা ".repeat(100), "আরও ".repeat(100));
        let row = &found(&text)[0];
        assert!(row.example.contains("শেষ|") && row.example.chars().count() < 60, "{row:?}");
    }
}
