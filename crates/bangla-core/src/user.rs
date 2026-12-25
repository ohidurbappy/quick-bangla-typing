//! What the engine has learned from one user: which word they meant by a
//! spelling, which words they use, and which words they put together.

use std::collections::HashMap;

const MAX_ENTRIES: usize = 4000;

#[derive(Clone, Copy, Default)]
struct Seen {
    count: u32,
    /// Logical time of last use, for forgetting.
    at: u32,
}

#[derive(Default)]
pub struct User {
    clock: u32,
    /// `kind` + parts joined by tabs. Kinds: `w word`, `p roman word`, `n previous word`.
    seen: HashMap<String, Seen>,
    /// Words in `seen` that the lexicon lacks, as units.
    own: HashMap<String, Vec<u8>>,
}

impl User {
    fn count(&self, key: String) -> u32 {
        self.seen.get(&key).map_or(0, |s| s.count)
    }

    /// Discount for a word given how it was typed and what came before it.
    pub fn bonus(&self, previous: Option<&str>, roman: &str, word: &str) -> f32 {
        if self.seen.is_empty() {
            return 0.0;
        }
        let grow = |n: u32, by: f32, max: f32| (by * (1.0 + n as f32).ln()).min(max);
        let picked = self.count(format!("p\t{roman}\t{word}"));
        // One deliberate choice is enough to flip a close call.
        let pick = if picked > 0 { 2.0 + grow(picked, 1.2, 5.0) } else { 0.0 };
        let used = grow(self.count(format!("w\t{word}")), 0.5, 2.0);
        let paired = previous.map_or(0.0, |p| grow(self.count(format!("n\t{p}\t{word}")), 1.5, 4.0));
        pick + used + paired
    }

    pub fn own_words(&self) -> impl Iterator<Item = (&str, &[u8])> {
        self.own.iter().map(|(w, u)| (w.as_str(), u.as_slice()))
    }

    /// Words this user has written after `previous`, most often first.
    pub fn followers(&self, previous: &str) -> Vec<(&str, u32)> {
        let prefix = format!("n\t{previous}\t");
        let mut out: Vec<(&str, u32)> =
            self.seen.iter().filter_map(|(k, s)| Some((k.strip_prefix(&prefix)?, s.count))).collect();
        out.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
        out
    }

    /// `units` is given when the lexicon does not have the word.
    pub fn learn(&mut self, previous: Option<&str>, roman: &str, word: &str, units: Option<Vec<u8>>) {
        self.clock += 1;
        let mut keys = vec![format!("w\t{word}")];
        if !roman.is_empty() {
            keys.push(format!("p\t{roman}\t{word}"));
        }
        if let Some(p) = previous {
            keys.push(format!("n\t{p}\t{word}"));
        }
        for k in keys {
            let s = self.seen.entry(k).or_default();
            s.count = s.count.saturating_add(1);
            s.at = self.clock;
        }
        if let Some(units) = units {
            self.own.insert(word.to_string(), units);
        }
        if self.seen.len() > MAX_ENTRIES {
            self.forget_oldest();
        }
    }

    fn forget_oldest(&mut self) {
        let mut ages: Vec<u32> = self.seen.values().map(|s| s.at).collect();
        ages.sort_unstable();
        let cut = ages[ages.len() / 4];
        self.seen.retain(|_, s| s.at > cut);
        let seen = &self.seen;
        self.own.retain(|w, _| seen.contains_key(&format!("w\t{w}")));
    }

    pub fn forget(&mut self, word: &str) {
        self.seen.retain(|k, _| k.rsplit('\t').next() != Some(word));
        self.own.remove(word);
    }

    /// One entry per line: count, age rank, key.
    pub fn export(&self) -> String {
        let mut rows: Vec<(&String, &Seen)> = self.seen.iter().collect();
        rows.sort_by(|a, b| a.1.at.cmp(&b.1.at).then(a.0.cmp(b.0)));
        rows.iter().map(|(k, s)| format!("{}\t{}\t{k}\n", s.count, s.at)).collect()
    }

    /// Unreadable lines are skipped: losing one habit beats losing them all.
    pub fn import(data: &str, units_if_unknown: impl Fn(&str) -> Option<Vec<u8>>) -> User {
        let mut u = User::default();
        for line in data.lines() {
            let mut parts = line.splitn(3, '\t');
            let (Some(count), Some(at), Some(key)) = (parts.next(), parts.next(), parts.next()) else { continue };
            let (Ok(count), Ok(at)) = (count.parse(), at.parse()) else { continue };
            if !matches!((key.as_bytes().first(), key.split('\t').count()), (Some(b'w'), 2) | (Some(b'p' | b'n'), 3)) {
                continue;
            }
            u.clock = u.clock.max(at);
            if let Some(word) = key.strip_prefix("w\t") {
                if let Some(units) = units_if_unknown(word) {
                    u.own.insert(word.to_string(), units);
                }
            }
            u.seen.insert(key.to_string(), Seen { count, at });
        }
        u
    }
}
