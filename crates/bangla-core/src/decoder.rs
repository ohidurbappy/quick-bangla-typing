//! Finds the Bangla words a roman string could stand for.
//!
//! `lexical` walks the lexicon trie and the input together, keeping the
//! cheapest few thousand (trie node, input position) states. `invent` does the
//! same for words nobody has told us about, steered by the spelling model.

use crate::channel::{self, Matches};
use crate::model::{IntMap, Model, EDGE};
use crate::trie::{Trie, NONE};
use crate::units::{self, HASANTA, UNIT_COUNT};
use std::cmp::Reverse;
use std::collections::BinaryHeap;

/// How much the language model counts relative to the spelling evidence.
pub const LM_WEIGHT: f32 = 0.85;
/// States this much worse than the best at their position are dropped.
const BEAM: f32 = 11.0;
const MAX_STATES: usize = 1500;
/// Joining a stem and a suffix that were never seen together.
const COMPOUND: f32 = 4.0;

/// State key: suffix trie (0 = main lexicon), stem word, node, and whether the
/// inherent vowel of the node's consonant has been accounted for. Ordered so
/// that everything reachable without consuming input has a larger key.
fn key(part: u64, stem: u32, node: u32, voiced: bool) -> u64 {
    debug_assert!(node < 1 << 23 && stem < 1 << 24);
    part << 48 | (stem as u64) << 24 | (node as u64) << 1 | voiced as u64
}

fn unkey(k: u64) -> (usize, u32, u32, bool) {
    ((k >> 48) as usize, (k >> 24) as u32 & 0xff_ffff, (k >> 1) as u32 & 0x7f_ffff, k & 1 == 1)
}

#[derive(Clone, Copy, PartialEq)]
struct Cost(f32);
impl Eq for Cost {}
impl PartialOrd for Cost {
    fn partial_cmp(&self, o: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Cost {
    fn cmp(&self, o: &Self) -> std::cmp::Ordering {
        self.0.total_cmp(&o.0)
    }
}

#[derive(Default)]
pub struct Lexical {
    /// (word, spelling cost)
    pub words: Vec<(u32, f32)>,
    /// (stem, suffix class, suffix id, spelling cost)
    pub compounds: Vec<(u32, usize, u32, f32)>,
    /// Trie nodes that account for the whole input, i.e. possible beginnings.
    pub prefixes: IntMap<u32, f32>,
}

/// The two units above a node, for choosing channel rows.
fn above(t: &Trie, node: u32) -> (Option<u8>, Option<u8>) {
    if node == 0 {
        return (None, None);
    }
    let p = t.parent[node as usize];
    (Some(t.label[node as usize]), (p != 0).then(|| t.label[p as usize]))
}

pub fn lexical(model: &Model, m: &Matches, n: usize) -> Lexical {
    let mut out = Lexical::default();
    let mut at: Vec<Vec<(u64, f32)>> = vec![Vec::new(); n + 1];
    at[0].push((key(0, 0, 0, false), 0.0));

    for pos in 0..=n {
        let mut arrived = std::mem::take(&mut at[pos]);
        let ahead = |k: u64, c: f32| {
            let (part, stem, node, _) = unkey(k);
            c + LM_WEIGHT
                * match part {
                    0 => model.words.best[node as usize],
                    _ => model.unigram(stem) + model.suffixes[part - 1].trie.best[node as usize],
                }
        };
        let limit = arrived.iter().map(|&(k, c)| ahead(k, c)).fold(f32::INFINITY, f32::min) + BEAM;
        arrived.retain(|&(k, c)| ahead(k, c) <= limit);
        if arrived.len() > MAX_STATES {
            arrived.select_nth_unstable_by(MAX_STATES, |a, b| ahead(a.0, a.1).total_cmp(&ahead(b.0, b.1)));
            arrived.truncate(MAX_STATES);
        }
        arrived.sort_unstable_by(|a, b| b.0.cmp(&a.0).then(b.1.total_cmp(&a.1)));

        // Smallest key first, so a state is final by the time it is expanded.
        let mut silent: BinaryHeap<Reverse<(u64, Cost)>> = BinaryHeap::new();
        let mut done = u64::MAX;
        loop {
            let from_heap = match (silent.peek(), arrived.last()) {
                (Some(Reverse((k, c))), Some(&(ak, ac))) => (*k, c.0) < (ak, ac),
                (Some(_), None) => true,
                (None, Some(_)) => false,
                (None, None) => break,
            };
            let (k, cost) = if from_heap {
                let Reverse((k, c)) = silent.pop().unwrap();
                (k, c.0)
            } else {
                arrived.pop().unwrap()
            };
            if k == done {
                continue;
            }
            done = k;
            let (part, stem, node, voiced) = unkey(k);
            let trie = if part == 0 { &model.words } else { &model.suffixes[part - 1].trie };

            let mut emit = |row: usize, to: u64, cost: f32| {
                let c = cost + model.channel.empty(row);
                if ahead(to, c) <= limit {
                    silent.push(Reverse((to, Cost(c))));
                }
                if pos < n {
                    for &(len, e) in m.at(pos, row) {
                        at[pos + len as usize].push((to, cost + e));
                    }
                }
            };

            // Context of the next unit; a suffix continues its stem.
            let (mut last, mut last2) = above(trie, node);
            if part != 0 && last.is_none() {
                (last, last2) = above(&model.words, model.words.node_of_word[stem as usize]);
            }
            let carrier = last.is_some_and(units::carries_inherent);

            for child in trie.children(node) {
                let unit = trie.label[child as usize];
                // A vowel sign replaces the inherent vowel, anything else follows it.
                if carrier && voiced == units::is_dependent(unit) {
                    continue;
                }
                emit(channel::unit_row(unit, last, last2), key(part as u64, stem, child, false), cost);
            }
            if carrier && !voiced {
                let joined = channel::is_joined(last.unwrap(), last2);
                emit(channel::inherent_row(last2, joined, false), key(part as u64, stem, node, true), cost);
            }

            if voiced {
                continue;
            }
            let word = trie.word[node as usize];
            if part == 0 && word != NONE {
                let class = units::is_vowel_final(last.unwrap()) as usize;
                let to = key(class as u64 + 1, word, 0, false);
                if ahead(to, cost + COMPOUND) <= limit {
                    silent.push(Reverse((to, Cost(cost + COMPOUND))));
                }
            }
            if pos == n && part == 0 && node != 0 {
                out.prefixes.insert(node, cost);
            }
            if word != NONE {
                let end = |cost: f32, out: &mut Lexical| match part {
                    0 => out.words.push((word, cost)),
                    _ => out.compounds.push((stem, part - 1, word, cost)),
                };
                if carrier {
                    let row = channel::inherent_row(last2, channel::is_joined(last.unwrap(), last2), true);
                    if pos == n {
                        end(cost + model.channel.empty(row), &mut out);
                    } else {
                        for &(len, e) in m.at(pos, row) {
                            if pos + len as usize == n {
                                end(cost + e, &mut out);
                            }
                        }
                    }
                } else if pos == n {
                    end(cost, &mut out);
                }
            }
        }
    }
    // A word may end both with and without its final vowel being typed.
    out.words.sort_unstable_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
    out.words.dedup_by_key(|w| w.0);
    out
}

/// The likeliest ways to finish the word, as (word, cost of the beginning).
/// `cost` ranks a completion given the word and the cost of its beginning.
pub fn completions(model: &Model, found: &Lexical, followers: &[(u32, f32)], want: usize) -> Vec<(u32, f32, u32)> {
    let words = &model.words;
    let mut out = Vec::new();
    // Words the context calls for that also match what is typed so far.
    for &(w, _) in followers {
        let end = words.node_of_word[w as usize];
        let (mut node, mut extra) = (end, 0);
        let mut best: Option<(f32, u32)> = None;
        while node != 0 {
            if let Some(&c) = found.prefixes.get(&node) {
                if best.is_none_or(|b| c + extra as f32 * 0.3 < b.0 + b.1 as f32 * 0.3) {
                    best = Some((c, extra));
                }
            }
            node = words.parent[node as usize];
            extra += 1;
        }
        if let Some((c, extra)) = best.filter(|b| b.1 > 0) {
            out.push((w, c, extra));
        }
    }
    // The commonest words regardless of context, best-first through the trie.
    let mut heap: BinaryHeap<Reverse<(Cost, u32, Cost, u32)>> = found
        .prefixes
        .iter()
        .map(|(&n, &c)| Reverse((Cost(c + LM_WEIGHT * words.best[n as usize]), n, Cost(c), 0)))
        .collect();
    let mut popped = 0;
    let mut taken = 0;
    while let Some(Reverse((rank, node, c, extra))) = heap.pop() {
        popped += 1;
        if popped > 1500 || taken >= want {
            break;
        }
        let w = words.word[node as usize];
        if w != NONE && extra > 0 {
            let own = c.0 + LM_WEIGHT * model.unigram(w);
            if own <= rank.0 + 1.0 {
                out.push((w, c.0, extra));
                taken += 1;
            }
        }
        for child in words.children(node) {
            heap.push(Reverse((Cost(c.0 + LM_WEIGHT * words.best[child as usize]), child, c, extra + 1)));
        }
    }
    out
}

/// Best spellings for a word outside the lexicon: (text units, total cost).
pub fn invent(model: &Model, m: &Matches, n: usize, want: usize) -> Vec<(Vec<u8>, f32)> {
    const WIDTH: usize = 48;
    #[derive(Clone, Copy)]
    struct State {
        prev: [u8; 3],
        voiced: bool,
        cost: f32,
        back: u32,
    }
    // Every unit written on any surviving path, linked back to the one before.
    let mut arena: Vec<(u8, u32)> = Vec::new();
    let mut at: Vec<Vec<State>> = vec![Vec::new(); n + 1];
    at[0].push(State { prev: [EDGE; 3], voiced: false, cost: 0.0, back: NONE });
    let mut ends: Vec<(u32, f32)> = Vec::new();

    let prune = |v: &mut Vec<State>| {
        v.sort_unstable_by(|a, b| (a.prev, a.voiced).cmp(&(b.prev, b.voiced)).then(a.cost.total_cmp(&b.cost)));
        v.dedup_by_key(|s| (s.prev, s.voiced));
        v.sort_unstable_by(|a, b| a.cost.total_cmp(&b.cost));
        v.truncate(WIDTH);
    };

    for pos in 0..=n {
        let mut frontier = std::mem::take(&mut at[pos]);
        // Silent steps (hasanta, a dropped vowel) stay at the same position;
        // no sensible spelling needs more than a few in a row.
        for _ in 0..4 {
            prune(&mut frontier);
            if frontier.is_empty() {
                break;
            }
            let limit = frontier[0].cost + 9.0;
            let mut silent = Vec::new();
            for s in &frontier {
                let unit_at = |i: usize| (s.prev[i] != EDGE).then_some(s.prev[i]);
                let (last, last2) = (unit_at(2), unit_at(1));
                let carrier = last.is_some_and(units::carries_inherent);
                let joined = carrier && channel::is_joined(last.unwrap(), last2);

                if carrier && !s.voiced {
                    let row = channel::inherent_row(last2, joined, false);
                    let c = s.cost + model.channel.empty(row);
                    silent.push(State { voiced: true, cost: c, ..*s });
                    if pos < n {
                        for &(len, e) in m.at(pos, row) {
                            at[pos + len as usize].push(State { voiced: true, cost: s.cost + e, ..*s });
                        }
                    }
                }
                if !s.voiced && last.is_some() && last != Some(HASANTA) {
                    let edge = s.cost + LM_WEIGHT * model.spelling_cost(s.prev, EDGE);
                    if !carrier {
                        if pos == n {
                            ends.push((s.back, edge));
                        }
                    } else {
                        let row = channel::inherent_row(last2, joined, true);
                        if pos == n {
                            ends.push((s.back, edge + model.channel.empty(row)));
                        } else {
                            for &(len, e) in m.at(pos, row) {
                                if pos + len as usize == n {
                                    ends.push((s.back, edge + e));
                                }
                            }
                        }
                    }
                }
                for unit in 0..UNIT_COUNT as u8 {
                    let dependent = units::is_dependent(unit);
                    if carrier && s.voiced == dependent || !carrier && dependent {
                        continue;
                    }
                    let row = channel::unit_row(unit, last, last2);
                    let quiet = model.channel.empty(row);
                    let hits = if pos < n { m.at(pos, row) } else { &[] };
                    if hits.is_empty() && s.cost + quiet > limit {
                        continue;
                    }
                    let c = s.cost + LM_WEIGHT * model.spelling_cost(s.prev, unit);
                    if c > limit {
                        continue;
                    }
                    let back = arena.len() as u32;
                    arena.push((unit, s.back));
                    let prev = [s.prev[1], s.prev[2], unit];
                    let to = |cost| State { prev, voiced: false, cost, back };
                    if c + quiet <= limit {
                        silent.push(to(c + quiet));
                    }
                    for &(len, e) in hits {
                        at[pos + len as usize].push(to(c + e));
                    }
                }
            }
            frontier = silent;
        }
    }

    ends.sort_by(|a, b| a.1.total_cmp(&b.1));
    let mut out: Vec<(Vec<u8>, f32)> = Vec::new();
    for (mut at, cost) in ends {
        let mut w = Vec::new();
        while at != NONE {
            let (u, back) = arena[at as usize];
            w.push(u);
            at = back;
        }
        w.reverse();
        if !out.iter().any(|(x, _)| *x == w) {
            out.push((w, cost));
            if out.len() == want {
                break;
            }
        }
    }
    out
}
