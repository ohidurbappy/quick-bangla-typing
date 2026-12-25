//! The model file: lexicon, language model, spelling model, channel model.
//!
//! Costs are negative log probabilities in nats, stored as one byte each.

use crate::channel::{Channel, Emission, ROWS};
use crate::text::{self, Token};
use crate::trie::{Trie, NONE};
use crate::units;
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

pub const MAGIC: &[u8; 8] = b"BNGLA\0\0\x01";
const SCALE: f32 = 12.0;

pub fn quantize(cost: f32) -> u8 {
    (cost * SCALE).round().clamp(0.0, 255.0) as u8
}

#[inline]
pub fn dequantize(q: u8) -> f32 {
    q as f32 / SCALE
}

/// Integer keys need mixing, not a cryptographic hash.
#[derive(Default)]
pub struct IntHasher(u64);
impl Hasher for IntHasher {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.write_u64(b as u64);
        }
    }
    fn write_u32(&mut self, x: u32) {
        self.write_u64(x as u64);
    }
    fn write_u64(&mut self, x: u64) {
        let h = (self.0 ^ x).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        self.0 = h ^ (h >> 32);
    }
}
pub type IntMap<K, V> = HashMap<K, V, BuildHasherDefault<IntHasher>>;

#[derive(Default)]
pub struct Writer(pub Vec<u8>);

impl Writer {
    pub fn varint(&mut self, mut v: u64) {
        while v >= 0x80 {
            self.0.push(v as u8 | 0x80);
            v >>= 7;
        }
        self.0.push(v as u8);
    }
    pub fn bytes(&mut self, b: &[u8]) {
        self.varint(b.len() as u64);
        self.0.extend_from_slice(b);
    }
}

pub struct Reader<'a>(pub &'a [u8]);

impl<'a> Reader<'a> {
    pub fn u8(&mut self) -> Option<u8> {
        let (&b, rest) = self.0.split_first()?;
        self.0 = rest;
        Some(b)
    }
    pub fn varint(&mut self) -> Option<u64> {
        let (mut v, mut shift) = (0u64, 0);
        loop {
            let b = self.u8()?;
            v |= ((b & 0x7f) as u64) << shift;
            if b < 0x80 {
                return Some(v);
            }
            shift += 7;
            if shift > 63 {
                return None;
            }
        }
    }
    pub fn bytes(&mut self) -> Option<&'a [u8]> {
        let n = self.varint()? as usize;
        if n > self.0.len() {
            return None;
        }
        let (a, b) = self.0.split_at(n);
        self.0 = b;
        Some(a)
    }
}

/// Word sequences seen in the corpus: one row of (next word, cost) per
/// context, and what it costs to fall back when a word is not in the row.
#[derive(Default)]
struct Rows {
    backoff: Vec<f32>,
    start: Vec<u32>,
    next: Vec<u32>,
    cost: Vec<u8>,
}

impl Rows {
    fn read(r: &mut Reader, contexts: usize) -> Option<Rows> {
        let backoff = r.bytes()?;
        if backoff.len() != contexts {
            return None;
        }
        let mut body = Reader(r.bytes()?);
        let mut rows = Rows { backoff: backoff.iter().map(|&b| dequantize(b)).collect(), ..Rows::default() };
        for _ in 0..contexts {
            rows.start.push(rows.next.len() as u32);
            let mut id = 0u64;
            for _ in 0..body.varint()? {
                id += body.varint()?;
                rows.next.push(id as u32);
                rows.cost.push(body.u8()?);
            }
        }
        rows.start.push(rows.next.len() as u32);
        Some(rows)
    }

    fn row(&self, ctx: u32) -> (&[u32], &[u8]) {
        let r = self.start[ctx as usize] as usize..self.start[ctx as usize + 1] as usize;
        (&self.next[r.clone()], &self.cost[r])
    }

    fn get(&self, ctx: u32, word: u32) -> Option<f32> {
        let (next, cost) = self.row(ctx);
        next.binary_search(&word).ok().map(|i| dequantize(cost[i]))
    }
}

/// What precedes the word being typed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Context {
    /// The previous word: an id, `Model::start()` at the start of a sentence,
    /// or `NONE` if it is not a known word.
    pub prev: u32,
    /// The word before that, likewise.
    pub prev2: u32,
}

pub const NO_CONTEXT: Context = Context { prev: NONE, prev2: NONE };

pub struct Suffixes {
    pub trie: Trie,
    pub cost: Vec<f32>,
}

pub struct Model {
    pub channel: Channel,
    pub words: Trie,
    unigram: Vec<f32>,
    bigrams: Rows,
    /// (prev2, prev) -> index into `trigrams`
    pairs: IntMap<u64, u32>,
    trigrams: Rows,
    /// Suffix lexicons for stems ending in a consonant and in a vowel.
    pub suffixes: [Suffixes; 2],
    spelling: IntMap<u32, f32>,
    /// Words never volunteered, only shown when spelled out.
    hidden: Vec<u32>,
    /// Whole-word spellings the channel cannot explain, sorted.
    aliases: Vec<(Box<[u8]>, u32, f32)>,
}

/// Start/end symbol of the spelling model.
pub const EDGE: u8 = 127;

pub fn spelling_key(gram: &[u8]) -> u32 {
    gram.iter().fold(gram.len() as u32, |k, &u| (k << 7) | u as u32)
}

impl Model {
    pub fn parse(data: &[u8]) -> Option<Model> {
        let mut r = Reader(data.strip_prefix(MAGIC)?);

        let mut rows = Vec::with_capacity(ROWS);
        if r.varint()? as usize != ROWS {
            return None;
        }
        for _ in 0..ROWS {
            let mut row = Vec::new();
            for _ in 0..r.varint()? {
                row.push(Emission { text: r.bytes()?.to_vec(), cost: dequantize(r.u8()?) });
            }
            rows.push(row);
        }

        let (labels, counts) = (r.bytes()?, r.bytes()?);
        let unigram: Vec<f32> = r.bytes()?.iter().map(|&q| dequantize(q)).collect();
        let words = Trie::from_parts(labels, counts, |w| *unigram.get(w as usize).unwrap_or(&30.0))?;
        let v = unigram.len();
        if words.node_of_word.len() != v {
            return None;
        }
        // Two extra contexts: the start of a sentence, and a number.
        let bigrams = Rows::read(&mut r, v + 2)?;

        let n = r.varint()? as usize;
        let mut pairs = IntMap::default();
        let mut key = 0u64;
        for i in 0..n {
            key += r.varint()?;
            pairs.insert(key, i as u32);
        }
        let trigrams = Rows::read(&mut r, n)?;

        let mut suffix = || -> Option<Suffixes> {
            let (labels, counts) = (r.bytes()?, r.bytes()?);
            let cost: Vec<f32> = r.bytes()?.iter().map(|&q| dequantize(q)).collect();
            let trie = Trie::from_parts(labels, counts, |w| *cost.get(w as usize).unwrap_or(&30.0))?;
            (trie.node_of_word.len() == cost.len()).then_some(Suffixes { trie, cost })
        };
        let suffixes = [suffix()?, suffix()?];

        let mut spelling = IntMap::default();
        let mut key = 0u64;
        for _ in 0..r.varint()? {
            key += r.varint()?;
            spelling.insert(key as u32, dequantize(r.u8()?));
        }
        let mut hidden = Vec::new();
        let mut id = 0u64;
        for _ in 0..r.varint()? {
            id += r.varint()?;
            hidden.push(id as u32);
        }
        let mut aliases = Vec::new();
        let mut roman: Vec<u8> = Vec::new();
        for _ in 0..r.varint()? {
            roman.truncate(r.varint()? as usize);
            roman.extend_from_slice(r.bytes()?);
            let id = Some(r.varint()? as u32).filter(|&i| (i as usize) < v)?;
            aliases.push((roman.as_slice().into(), id, dequantize(r.u8()?)));
        }
        Some(Model {
            channel: Channel::new(rows),
            words,
            unigram,
            bigrams,
            pairs,
            trigrams,
            suffixes,
            spelling,
            hidden,
            aliases,
        })
    }

    pub fn word_count(&self) -> usize {
        self.unigram.len()
    }

    /// Words with an irregular spelling equal to `roman`: (word, spelling cost).
    pub fn aliases(&self, roman: &str) -> impl Iterator<Item = (u32, f32)> + '_ {
        let roman = roman.to_ascii_lowercase();
        let from = self.aliases.partition_point(|a| *a.0 < *roman.as_bytes());
        self.aliases[from..].iter().take_while(move |a| *a.0 == *roman.as_bytes()).map(|a| (a.1, a.2))
    }

    /// The context id for the start of a sentence.
    pub fn start(&self) -> u32 {
        self.unigram.len() as u32
    }

    /// The context id for a number.
    pub fn number(&self) -> u32 {
        self.unigram.len() as u32 + 1
    }

    /// What `before`, the text left of the caret, says about the next word.
    pub fn context(&self, before: &str) -> Context {
        // Two words back is all that matters; do not scan a whole document.
        let mut from = before.len().saturating_sub(200);
        while !before.is_char_boundary(from) {
            from += 1;
        }
        let mut ctx = if from == 0 { Context { prev: self.start(), prev2: NONE } } else { NO_CONTEXT };
        for token in text::tokens(&units::normalize(&before[from..])) {
            let id = match token {
                Token::Word(w) => self.words.word_id(w).unwrap_or(NONE),
                Token::Number => self.number(),
                Token::Foreign => NONE,
                Token::Stop => {
                    ctx = Context { prev: self.start(), prev2: NONE };
                    continue;
                }
            };
            ctx = Context { prev: id, prev2: ctx.prev };
        }
        ctx
    }

    pub fn is_hidden(&self, word: u32) -> bool {
        self.hidden.binary_search(&word).is_ok()
    }

    pub fn unigram(&self, word: u32) -> f32 {
        self.unigram[word as usize]
    }

    fn trigram_row(&self, ctx: Context) -> Option<u32> {
        if ctx.prev2 == NONE || ctx.prev == NONE {
            return None;
        }
        self.pairs.get(&((ctx.prev2 as u64) << 32 | ctx.prev as u64)).copied()
    }

    /// Cost of `word` coming next.
    pub fn cost(&self, ctx: Context, word: u32) -> f32 {
        let mut fallback = 0.0;
        if let Some(row) = self.trigram_row(ctx) {
            if let Some(c) = self.trigrams.get(row, word) {
                return c;
            }
            fallback = self.trigrams.backoff[row as usize];
        }
        if ctx.prev == NONE {
            return self.unigram(word);
        }
        fallback
            + self
                .bigrams
                .get(ctx.prev, word)
                .unwrap_or_else(|| self.bigrams.backoff[ctx.prev as usize] + self.unigram(word))
    }

    /// Words known to follow this context, cheapest first, at most `limit`.
    pub fn followers(&self, ctx: Context, limit: usize) -> Vec<(u32, f32)> {
        let mut out: Vec<(u32, f32)> = Vec::new();
        let mut fallback = 0.0;
        if let Some(row) = self.trigram_row(ctx) {
            let (next, cost) = self.trigrams.row(row);
            out.extend(next.iter().zip(cost).map(|(&w, &c)| (w, dequantize(c))));
            fallback = self.trigrams.backoff[row as usize];
        }
        if ctx.prev != NONE {
            let known = out.len();
            let (next, cost) = self.bigrams.row(ctx.prev);
            for (&w, &c) in next.iter().zip(cost) {
                // Trigram rows are sorted by id, as is this one.
                if out[..known].binary_search_by_key(&w, |x| x.0).is_err() {
                    out.push((w, fallback + dequantize(c)));
                }
            }
        }
        if out.len() > limit {
            out.select_nth_unstable_by(limit, |a, b| a.1.total_cmp(&b.1));
            out.truncate(limit);
        }
        out.sort_by(|a, b| a.1.total_cmp(&b.1));
        out
    }

    /// Cost of unit `next` after `prev` (most recent last) in the spelling of
    /// a Bangla word, known or not.
    pub fn spelling_cost(&self, prev: [u8; 3], next: u8) -> f32 {
        let gram = [prev[0], prev[1], prev[2], next];
        for skip in 0..4 {
            if let Some(c) = self.spelling.get(&spelling_key(&gram[skip..])) {
                return c + skip as f32 * 0.9;
            }
        }
        16.0
    }
}
