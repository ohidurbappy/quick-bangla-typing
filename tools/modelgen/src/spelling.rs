//! Learns the channel model from romanised word pairs, by expectation
//! maximisation over all ways to split the roman letters among the slots.

use crate::parallel;
use bangla_core::channel::{word_rows, MAX_EMIT, ROWS};
use bangla_core::units::{self, tokenize, UNITS, UNIT_COUNT};
use std::collections::HashMap;
use std::path::Path;

pub struct Pair {
    pub bangla: String,
    pub units: Vec<u8>,
    pub roman: String,
    pub weight: f32,
}

fn field<'a>(line: &'a str, name: &str) -> Option<&'a str> {
    let at = line.find(&format!("\"{name}\": "))? + name.len() + 4;
    let rest = &line[at..];
    match rest.strip_prefix('"') {
        Some(s) => s.split('"').next(),
        None => rest.split([',', '}']).next(),
    }
}

/// Read one of the Aksharantar JSON-lines files.
pub fn pairs(path: &Path) -> Vec<Pair> {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    text.lines()
        .filter_map(|l| {
            let bangla = units::normalize(field(l, "native word")?);
            let roman = field(l, "english word")?.to_ascii_lowercase();
            if !roman.bytes().all(|b| b.is_ascii_lowercase()) || roman.is_empty() {
                return None;
            }
            // People's own romanisations count for more than mined ones, and
            // mined ones only count if the miner was confident.
            let weight = match field(l, "source")? {
                "IndicCorp" | "Samanantar" | "Wikidata" => {
                    let score: f32 = field(l, "score")?.trim().parse().ok()?;
                    if score < -0.25 {
                        return None;
                    }
                    0.15
                }
                _ => 1.0,
            };
            Some(Pair { units: tokenize(&bangla)?, bangla, roman, weight })
        })
        .collect()
}

type Table = Vec<HashMap<Vec<u8>, f64>>;

/// Spellings to start from, so that training aligns letters to the right
/// sounds; also the spellings that must stay possible whatever the data says.
const KNOWN: &[(&str, &str)] = &[
    ("অ", "o a"),
    ("আ", "a aa"),
    ("ই", "i e"),
    ("ঈ", "i ee ei"),
    ("উ", "u oo"),
    ("ঊ", "u oo"),
    ("ঋ", "ri rri"),
    ("এ", "e a"),
    ("ঐ", "oi oy"),
    ("ও", "o w"),
    ("ঔ", "ou ow"),
    ("া", "a aa"),
    ("ি", "i e"),
    ("ী", "i ee"),
    ("ু", "u oo"),
    ("ূ", "u oo"),
    ("ৃ", "ri rri"),
    ("ে", "e a"),
    ("ৈ", "oi oy"),
    ("ো", "o"),
    ("ৌ", "ou ow"),
    ("ক", "k c q"),
    ("খ", "kh"),
    ("গ", "g"),
    ("ঘ", "gh"),
    ("ঙ", "ng n"),
    ("চ", "ch c"),
    ("ছ", "ch chh s c"),
    ("জ", "j z"),
    ("ঝ", "jh"),
    ("ঞ", "n"),
    ("ট", "t"),
    ("ঠ", "th t"),
    ("ড", "d"),
    ("ঢ", "dh d"),
    ("ণ", "n"),
    ("ত", "t"),
    ("থ", "th"),
    ("দ", "d"),
    ("ধ", "dh"),
    ("ন", "n"),
    ("প", "p"),
    ("ফ", "f ph"),
    ("ব", "b v w"),
    ("ভ", "v bh"),
    ("ম", "m"),
    ("য", "j z y"),
    ("র", "r"),
    ("ল", "l"),
    ("শ", "sh s"),
    ("ষ", "sh s"),
    ("স", "s sh"),
    ("হ", "h"),
    ("\u{09DC}", "r"),
    ("\u{09DD}", "rh r"),
    ("\u{09DF}", "y"),
    ("ক্ষ", "kkh ksh kh"),
    ("জ্ঞ", "gg gy gn"),
    ("্য", "y"),
    ("্ব", "w b"),
    ("\u{200D}্য", "y"),
    ("ৎ", "t"),
    ("ং", "ng n"),
    ("ঃ", "h"),
    ("ঁ", "n"),
];

fn known(row: usize) -> Vec<&'static str> {
    if row >= 4 * UNIT_COUNT {
        return vec!["o"];
    }
    let unit = UNITS[row % UNIT_COUNT];
    KNOWN.iter().find(|k| k.0 == unit).map_or(vec![], |k| k.1.split(' ').collect())
}

fn initial(row: usize, text: &[u8]) -> f64 {
    if known(row).iter().any(|k| k.as_bytes() == text) {
        return 0.3;
    }
    match text.len() {
        0 => 0.05,
        n => 1e-3 / 26f64.powi(n as i32 - 1),
    }
}

const SPOKEN_A: f32 = 1.0;

/// Costs per row, in nats.
pub fn train(pairs: &[Pair]) -> Vec<Vec<(Vec<u8>, f32)>> {
    let chunks: Vec<&[Pair]> = pairs.chunks(4000).collect();
    let mut table: Option<Table> = None;
    for round in 0..8 {
        let p = |row: usize, text: &[u8]| match &table {
            None => initial(row, text),
            Some(t) => t[row].get(text).copied().unwrap_or(0.0),
        };
        let counted = parallel(&chunks, |chunk| {
            let mut counts: Table = vec![HashMap::new(); ROWS];
            let mut loss = 0.0;
            for pair in *chunk {
                loss += count(pair, &p, &mut counts);
            }
            (counts, loss)
        });
        let mut total: Table = vec![HashMap::new(); ROWS];
        let mut loss = 0.0;
        for (counts, l) in counted {
            loss += l;
            for (row, c) in counts.into_iter().enumerate() {
                for (k, v) in c {
                    *total[row].entry(k).or_default() += v;
                }
            }
        }
        for row in &mut total {
            let sum: f64 = row.values().sum();
            row.retain(|_, v| *v / sum > 1e-5);
            row.values_mut().for_each(|v| *v /= sum);
        }
        println!("channel round {round}: {:.3} nats/pair", loss / pairs.len() as f64);
        table = Some(total);
    }
    let table = table.unwrap();
    (0..ROWS)
        .map(|row| {
            // Rows with little data lean on the same unit's plain row.
            let mut costs: HashMap<Vec<u8>, f32> = HashMap::new();
            for source in [row, if row < 4 * UNIT_COUNT { row % UNIT_COUNT } else { row }] {
                for (k, &v) in &table[source] {
                    let extra = if source == row { 0.0 } else { 1.5 };
                    let c = -(v as f32).ln() + extra;
                    if c < 9.0 {
                        let e = costs.entry(k.clone()).or_insert(c);
                        *e = e.min(c);
                    }
                }
            }
            // The pairs lean on scholarly spellings, where "a" is the inherent
            // vowel (kal for কল). People typing Bangla mean আ by "a" and write
            // "o" for the inherent vowel.
            if row >= 4 * UNIT_COUNT || UNITS[row % UNIT_COUNT] == "অ" {
                if let Some(c) = costs.get_mut(b"a".as_slice()) {
                    *c += SPOKEN_A;
                }
            }
            for k in known(row) {
                let e = costs.entry(k.as_bytes().to_vec()).or_insert(3.0);
                *e = e.min(3.0);
            }
            if row < 4 * UNIT_COUNT && UNITS[row % UNIT_COUNT] == "ঁ" {
                costs.insert(b"^".to_vec(), 0.1);
            }
            let mut v: Vec<_> = costs.into_iter().collect();
            v.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
            v
        })
        .collect()
}

/// Forward-backward over one pair; returns its loss.
fn count(pair: &Pair, p: &impl Fn(usize, &[u8]) -> f64, counts: &mut Table) -> f64 {
    let rows = word_rows(&pair.units);
    let r = pair.roman.as_bytes();
    let (s, n) = (rows.len(), r.len());
    let w = n + 1;
    // e[slot][from][len]
    let mut e = vec![0f64; s * w * (MAX_EMIT + 1)];
    for (i, &row) in rows.iter().enumerate() {
        for from in 0..=n {
            for len in 0..=MAX_EMIT.min(n - from) {
                e[(i * w + from) * (MAX_EMIT + 1) + len] = p(row, &r[from..from + len]);
            }
        }
    }
    let at = |i: usize, from: usize, len: usize| e[(i * w + from) * (MAX_EMIT + 1) + len];
    let mut fwd = vec![0f64; (s + 1) * w];
    let mut bwd = vec![0f64; (s + 1) * w];
    fwd[0] = 1.0;
    bwd[s * w + n] = 1.0;
    for i in 0..s {
        for from in 0..=n {
            for len in 0..=MAX_EMIT.min(n - from) {
                fwd[(i + 1) * w + from + len] += fwd[i * w + from] * at(i, from, len);
            }
        }
    }
    for i in (0..s).rev() {
        for from in 0..=n {
            for len in 0..=MAX_EMIT.min(n - from) {
                bwd[i * w + from] += at(i, from, len) * bwd[(i + 1) * w + from + len];
            }
        }
    }
    let total = fwd[s * w + n];
    if total <= 1e-280 {
        return 0.0;
    }
    for i in 0..s {
        for from in 0..=n {
            for len in 0..=MAX_EMIT.min(n - from) {
                let c = fwd[i * w + from] * at(i, from, len) * bwd[(i + 1) * w + from + len] / total;
                if c > 1e-6 {
                    *counts[rows[i]].entry(r[from..from + len].to_vec()).or_default() += c * pair.weight as f64;
                }
            }
        }
    }
    -total.ln()
}
