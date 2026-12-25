//! The channel model: how people spell Bangla sounds in roman letters.
//!
//! A word is a sequence of *slots*, each of which emits zero or more roman
//! letters with a learned cost. There is a slot per unit, and one for every
//! inherent vowel. What a slot emits depends only on its *row*: the unit, plus
//! where in the word it stands.

use crate::units::{self, HASANTA, UNIT_COUNT};

const CONTEXTS: usize = 4;
const PLAIN: usize = 0;
const INITIAL: usize = 1;
const JOINED: usize = 2;
const DOUBLED: usize = 3;

const INHERENT: usize = CONTEXTS * UNIT_COUNT;
pub const ROWS: usize = INHERENT + 5;
/// Longest roman string one slot can emit.
pub const MAX_EMIT: usize = 4;

/// Row of a unit given the two units before it.
#[inline]
pub fn unit_row(unit: u8, prev: Option<u8>, prev2: Option<u8>) -> usize {
    let ctx = match (prev, prev2) {
        (None, _) => INITIAL,
        (Some(HASANTA), Some(p)) if same_stop(p, unit) => DOUBLED,
        (Some(HASANTA), _) => JOINED,
        _ => PLAIN,
    };
    ctx * UNIT_COUNT + unit as usize
}

/// ত্ত, and also চ্ছ or দ্ধ: usually typed with a single or doubled first letter.
fn same_stop(a: u8, b: u8) -> bool {
    a == b || matches!((a, b), (21, 22) | (23, 24) | (26, 27) | (28, 29) | (31, 32) | (33, 34) | (36, 37) | (38, 39))
}

/// Row of the inherent vowel after `unit`. The vowel is nearly always typed in
/// the first syllable, often dropped later, and kept at the end mostly after a
/// conjunct (কর্ম is "kormo" but নাম is "nam").
#[inline]
pub fn inherent_row(prev: Option<u8>, prev_unit_joined: bool, last: bool) -> usize {
    INHERENT
        + match (last, prev_unit_joined, prev) {
            (true, false, _) => 0,
            (true, true, _) => 1,
            (false, true, _) => 2,
            (false, false, None) => 3,
            (false, false, Some(_)) => 4,
        }
}

/// Whether the consonant `unit` closes a conjunct.
#[inline]
pub fn is_joined(unit: u8, prev: Option<u8>) -> bool {
    prev == Some(HASANTA) || (56..=60).contains(&unit)
}

/// The rows a whole word passes through, in order.
pub fn word_rows(w: &[u8]) -> Vec<usize> {
    let mut rows = Vec::with_capacity(w.len() * 2);
    for (i, &u) in w.iter().enumerate() {
        let prev = i.checked_sub(1).map(|j| w[j]);
        let prev2 = i.checked_sub(2).map(|j| w[j]);
        rows.push(unit_row(u, prev, prev2));
        if units::carries_inherent(u) && !w.get(i + 1).is_some_and(|&n| units::is_dependent(n)) {
            rows.push(inherent_row(prev, is_joined(u, prev), i + 1 == w.len()));
        }
    }
    rows
}

pub struct Emission {
    pub text: Vec<u8>,
    pub cost: f32,
}

pub struct Channel {
    pub rows: Vec<Vec<Emission>>,
    empty: Vec<f32>,
}

/// Units a capital letter asks for by name.
fn capital_means(c: u8) -> &'static [&'static str] {
    match c {
        b'T' => &["ট", "ঠ"],
        b'D' => &["ড", "ঢ"],
        b'N' => &["ণ", "ঙ", "ঞ", "ং"],
        b'S' => &["শ", "ষ", "ক্ষ"],
        b'R' => &["\u{09DC}", "\u{09DD}"],
        b'O' => &["ও", "ো", "ঐ", "ঔ", "ৈ", "ৌ"],
        b'I' => &["ঈ", "ী", "ঐ", "ৈ"],
        b'U' => &["ঊ", "ূ", "ঔ", "ৌ"],
        _ => &[],
    }
}

impl Channel {
    pub fn new(rows: Vec<Vec<Emission>>) -> Channel {
        let empty =
            rows.iter().map(|r| r.iter().find(|e| e.text.is_empty()).map_or(f32::INFINITY, |e| e.cost)).collect();
        Channel { rows, empty }
    }

    #[inline]
    pub fn empty(&self, row: usize) -> f32 {
        self.empty[row]
    }

    /// Everything each row can emit at each position of `input`.
    pub fn matches(&self, input: &[u8]) -> Matches {
        let lower = input.to_ascii_lowercase();
        let mut m = Matches { start: Vec::with_capacity((input.len() + 1) * ROWS), hits: Vec::new() };
        for pos in 0..input.len() {
            for (row, emissions) in self.rows.iter().enumerate() {
                m.start.push(m.hits.len() as u32);
                for e in emissions {
                    if !e.text.is_empty() && lower[pos..].starts_with(&e.text) {
                        let cost = case_cost(&input[pos..pos + e.text.len()], pos, row, e.cost);
                        m.hits.push((e.text.len() as u8, cost));
                    }
                }
            }
        }
        m.start.push(m.hits.len() as u32);
        m
    }

    /// Cheapest way for `word` to have been typed as `input`: in full, and as
    /// the beginning of a longer spelling.
    pub fn align(&self, word: &[u8], n: usize, m: &Matches) -> (f32, f32) {
        let mut at = vec![f32::INFINITY; n + 1];
        at[0] = 0.0;
        let mut begun = f32::INFINITY;
        for row in word_rows(word) {
            begun = begun.min(at[n]);
            let mut next: Vec<f32> = at.iter().map(|c| c + self.empty(row)).collect();
            for (pos, &c) in at[..n].iter().enumerate() {
                if c.is_finite() {
                    for &(len, cost) in m.at(pos, row) {
                        let to = &mut next[pos + len as usize];
                        *to = to.min(c + cost);
                    }
                }
            }
            at = next;
        }
        (at[n], begun)
    }
}

fn case_cost(typed: &[u8], pos: usize, row: usize, cost: f32) -> f32 {
    let unit = (row < INHERENT).then(|| units::UNITS[row % UNIT_COUNT]);
    let mut out = cost;
    for (i, &c) in typed.iter().enumerate() {
        let wanted = capital_means(c);
        if wanted.is_empty() {
            continue;
        }
        if unit.is_some_and(|u| wanted.contains(&u)) {
            out = out.min(0.3);
        } else {
            // The first letter may be a capital out of habit.
            out += if pos + i == 0 { 2.0 } else { 4.0 };
        }
    }
    out
}

pub struct Matches {
    start: Vec<u32>,
    hits: Vec<(u8, f32)>,
}

impl Matches {
    #[inline]
    pub fn at(&self, pos: usize, row: usize) -> &[(u8, f32)] {
        let i = pos * ROWS + row;
        &self.hits[self.start[i] as usize..self.start[i + 1] as usize]
    }
}
