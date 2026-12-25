//! A static trie laid out breadth-first, so every parent has a smaller index
//! than its children and siblings are contiguous. The decoder relies on both.

use crate::units;

pub const NONE: u32 = u32::MAX;

#[derive(Default)]
pub struct Trie {
    pub label: Vec<u8>,
    /// `first[n]..first[n + 1]` are the children of `n`.
    first: Vec<u32>,
    pub parent: Vec<u32>,
    /// Word id at this node, or `NONE`. Ids count terminals in index order.
    pub word: Vec<u32>,
    pub node_of_word: Vec<u32>,
    /// Cheapest word cost in the subtree, a lower bound used for pruning and
    /// for best-first completion.
    pub best: Vec<f32>,
}

impl Trie {
    /// `child_counts` and `labels` are in node order; bit 7 of a label marks
    /// the end of a word.
    pub fn from_parts(labels: &[u8], child_counts: &[u8], word_cost: impl Fn(u32) -> f32) -> Option<Trie> {
        let n = labels.len();
        if n == 0 || child_counts.len() != n {
            return None;
        }
        let mut t = Trie {
            label: labels.iter().map(|l| l & 0x7f).collect(),
            first: Vec::with_capacity(n + 1),
            parent: vec![0; n],
            word: vec![NONE; n],
            node_of_word: Vec::new(),
            best: vec![f32::INFINITY; n],
        };
        let mut next = 1u32;
        for (i, &c) in child_counts.iter().enumerate() {
            t.first.push(next);
            let end = next + c as u32;
            if end as usize > n || (c > 0 && next as usize <= i) {
                return None;
            }
            t.parent[next as usize..end as usize].fill(i as u32);
            next = end;
            if labels[i] & 0x80 != 0 {
                let id = t.node_of_word.len() as u32;
                t.word[i] = id;
                t.best[i] = word_cost(id);
                t.node_of_word.push(i as u32);
            }
        }
        if next as usize != n || t.label.iter().any(|&l| l as usize >= units::UNIT_COUNT) {
            return None;
        }
        t.first.push(next);
        for i in (1..n).rev() {
            let p = t.parent[i] as usize;
            t.best[p] = t.best[p].min(t.best[i]);
        }
        Some(t)
    }

    /// Serialised form of a trie over `words`, plus the order in which word
    /// ids were assigned (index into `words` for each id).
    pub fn layout(words: &[Vec<u8>]) -> (Vec<u8>, Vec<u8>, Vec<usize>) {
        let mut order: Vec<usize> = (0..words.len()).collect();
        order.sort_by(|&a, &b| words[a].cmp(&words[b]));
        order.dedup_by(|a, b| words[*a] == words[*b]);
        let (mut labels, mut counts, mut ids) = (Vec::new(), Vec::new(), Vec::new());
        // Each queue entry is a run of sorted words sharing a prefix.
        let mut level = vec![(0u8, 0usize, order.len())];
        let mut depth = 0;
        while !level.is_empty() {
            let mut next = Vec::new();
            for (label, mut lo, hi) in level {
                let terminal = lo < hi && words[order[lo]].len() == depth;
                if terminal {
                    ids.push(order[lo]);
                    lo += 1;
                }
                let mut children = 0u8;
                while lo < hi {
                    let l = words[order[lo]][depth];
                    let end = lo + order[lo..hi].partition_point(|&w| words[w][depth] == l);
                    next.push((l, lo, end));
                    children += 1;
                    lo = end;
                }
                labels.push(label | if terminal { 0x80 } else { 0 });
                counts.push(children);
            }
            level = next;
            depth += 1;
        }
        (labels, counts, ids)
    }

    #[inline]
    pub fn children(&self, node: u32) -> std::ops::Range<u32> {
        self.first[node as usize]..self.first[node as usize + 1]
    }

    pub fn find(&self, units: &[u8]) -> Option<u32> {
        let mut node = 0;
        for &u in units {
            node = self.children(node).find(|&c| self.label[c as usize] == u)?;
        }
        Some(node)
    }

    pub fn word_id(&self, text: &str) -> Option<u32> {
        let node = self.find(&units::tokenize(text)?)?;
        Some(self.word[node as usize]).filter(|&w| w != NONE)
    }

    pub fn units_at(&self, mut node: u32) -> Vec<u8> {
        let mut out = Vec::new();
        while node != 0 {
            out.push(self.label[node as usize]);
            node = self.parent[node as usize];
        }
        out.reverse();
        out
    }

    pub fn word_text(&self, id: u32) -> String {
        units::detokenize(&self.units_at(self.node_of_word[id as usize]))
    }

    pub fn len(&self) -> usize {
        self.label.len()
    }

    pub fn is_empty(&self) -> bool {
        self.label.len() <= 1
    }
}
