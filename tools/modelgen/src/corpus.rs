//! Lexicon and language model from running text.

use crate::{parallel, spelling, THREADS};
use bangla_core::channel::{Channel, Emission};
use bangla_core::model::{quantize, spelling_key, IntMap, Writer, EDGE, MAGIC};
use bangla_core::text::{tokens, Token};
use bangla_core::trie::Trie;
use bangla_core::units::{self, tokenize};
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

/// (file, weight of one occurrence, whether every line can be trusted)
///
/// Weights steer towards what people type: conversation and ordinary prose
/// over encyclopedia boilerplate and web-shop text.
const SOURCES: &[(&str, f32, bool)] = &[
    ("wiki.txt", 0.5, true),
    ("gv.txt", 2.0, true),
    ("qed.txt", 2.0, true),
    ("tat.txt", 2.0, true),
    ("cca.txt", 0.3, true),
    ("os.txt", 1.0, false),
];
const VOCABULARY: usize = 160_000;
/// Keep an n-gram only if it beats backing off by this much, times its count.
const BIGRAM_GAIN: f32 = 9.0;
const TRIGRAM_GAIN: f32 = 14.0;
const DISCOUNT: f32 = 0.7;
const ALIAS_COST: f32 = 2.5;

/// Contents never offered as a completion or prediction.
const HIDDEN: &[&str] = &["চুদ", "চোদ", "মাগি", "মাগী", "খানকি", "পর্ন", "পর্ণ", "সেক্স", "বেশ্যা", "হস্তমৈথুন"];

/// Endings that attach to almost any noun: after a consonant, after a vowel.
const SUFFIXES: [&str; 2] = [
    "ে ের েরও েরই েরা েরাও েরাই েতে েও েই কে কেও কেই দের দেরও দেরই দেরকে টা টাও টাই টার টাকে টাতে টি টিও টিই টির টিকে টিতে \
     গুলো গুলোও গুলোই গুলোর গুলোকে গুলোতে গুলি গুলির গুলিকে গুলিতে সহ মতো ভাবে জন ও ই খানা খানি টুকু সমূহ সমূহের গণ গণের",
    "র রও রই রা রাও রাই তে তেও তেই য় য়ও য়ই কে কেও কেই দের দেরও দেরই দেরকে টা টাও টাই টার টাকে টাতে টি টিও টিই টির টিকে টিতে \
     গুলো গুলোও গুলোই গুলোর গুলোকে গুলোতে গুলি গুলির গুলিকে গুলিতে সহ মতো ভাবে জন ও ই খানা খানি টুকু সমূহ সমূহের গণ গণের",
];

/// Spellings everybody uses and no data set records: chat shorthand, and a few
/// conventional forms that sound like something else.
const SHORTHAND: &str = "\
    eid ঈদ, vai ভাই, kal কাল, jam জ্যাম, r আর, ar আর, amr আমার, amy আমি, tmi তুমি, tmr তোমার, tmk তোমাকে, amk আমাকে, \
    apnr আপনার, kmn কেমন, kmne কেমনে, knu কেন, kno কেন, keno কেন, kn কেন, vlo ভালো, valo ভালো, bhlo ভালো, hbe হবে, \
    hobe হবে, krbo করবো, krte করতে, kre করে, korbo করবো, blo বলো, bolo বলো, ase আছে, ache আছে, asi আছি, achi আছি, \
    aso আছো, nai নাই, ni নি, na না, ki কি, jdi যদি, jodi যদি, kintu কিন্তু, knt কিন্তু, thik ঠিক, thk ঠিক, tk টাকা, \
    taka টাকা, dhonnobad ধন্যবাদ, dhnnbad ধন্যবাদ, onk অনেক, onek অনেক, sb সব, akhn এখন, ekhn এখন, tkn তখন, jkhn যখন, \
    kokhn কখন, kicu কিছু, kichu কিছু, sundor সুন্দর, plz প্লিজ, pls প্লিজ, sry সরি, sorry সরি, thanks থ্যাংকস, \
    hello হ্যালো, hi হাই, ok ওকে, okay ওকে, bye বাই, fb ফেসবুক, hm হুম, hmm হুম, ha হ্যাঁ, hae হ্যাঁ, haan হ্যাঁ, \
    hya হ্যাঁ, inshallah ইনশাআল্লাহ, mashallah মাশাআল্লাহ, alhamdulillah আলহামদুলিল্লাহ, assalamualaikum আসসালামুআলাইকুম, \
    assalamu আসসালামু, asholamu আসসালামু";

const NONE: u64 = (1 << 18) - 1;

/// One line in this many is kept out of training, for evaluation.
pub fn held_out(line: &str) -> bool {
    line.bytes().fold(7u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32)) % 150 == 0
}

fn chunks(text: &str) -> Vec<&str> {
    let size = text.len() / (THREADS * 4) + 1;
    let mut out = Vec::new();
    let mut rest = text;
    while rest.len() > size {
        let cut = rest.as_bytes()[size..].iter().position(|&b| b == b'\n').map_or(rest.len(), |i| size + i + 1);
        let (a, b) = rest.split_at(cut);
        out.push(a);
        rest = b;
    }
    out.push(rest);
    out
}

fn count_words(text: &str, accept: impl Fn(&str) -> bool + Sync) -> HashMap<String, u32> {
    let parts = parallel(&chunks(text), |chunk| {
        let mut m: HashMap<String, u32> = HashMap::new();
        for line in chunk.lines().filter(|l| !held_out(l)) {
            let line = units::normalize(line);
            if accept(&line) {
                for t in tokens(&line) {
                    if let Token::Word(w) = t {
                        match m.get_mut(w) {
                            Some(c) => *c += 1,
                            None => {
                                m.insert(w.to_string(), 1);
                            }
                        }
                    }
                }
            }
        }
        m
    });
    let mut parts = parts.into_iter();
    let mut all = parts.next().unwrap();
    for p in parts {
        for (k, v) in p {
            *all.entry(k).or_default() += v;
        }
    }
    all
}

/// Subtitles include lines mangled by character recognition. Believe a line
/// only if nearly all of its words also occur in edited text.
fn plausible(line: &str, trusted: &HashMap<String, u32>) -> bool {
    let (mut good, mut all) = (0, 0);
    for t in tokens(line) {
        if let Token::Word(w) = t {
            all += 1;
            good += (trusted.get(w).is_some_and(|&c| c >= 3)) as u32;
        }
    }
    all > 0 && good * 10 >= all * 9
}

pub fn build(data: &Path) -> Vec<u8> {
    let started = std::time::Instant::now();
    let log = |what: &str| println!("[{:>5.1}s] {what}", started.elapsed().as_secs_f32());

    let texts: Vec<String> = SOURCES
        .iter()
        .map(|(f, ..)| std::fs::read_to_string(data.join(f)).unwrap_or_else(|e| panic!("{f}: {e}")))
        .collect();
    log("read corpora");

    let mut weighted: HashMap<String, f32> = HashMap::new();
    let mut trusted: HashMap<String, u32> = HashMap::new();
    for ((file, weight, clean), text) in SOURCES.iter().zip(&texts) {
        let counts = if *clean { count_words(text, |_| true) } else { count_words(text, |l| plausible(l, &trusted)) };
        log(&format!("{file}: {:.1}M words", counts.values().map(|&c| c as f64).sum::<f64>() / 1e6));
        for (w, c) in counts {
            *weighted.entry(w.clone()).or_default() += c as f32 * weight;
            if *clean {
                *trusted.entry(w).or_default() += c;
            }
        }
    }
    let dev: Vec<String> = SOURCES
        .iter()
        .zip(&texts)
        .filter(|((f, ..), _)| *f != "cca.txt")
        .flat_map(|((_, _, clean), t)| {
            t.lines()
                .filter(|l| held_out(l) && l.len() < 600)
                .map(units::normalize)
                .filter(|l| *clean || plausible(l, &trusted))
                .step_by(if *clean { 1 } else { 5 })
                .take(4000)
                .collect::<Vec<_>>()
        })
        .collect();
    std::fs::write(data.join("dev.txt"), dev.join("\n")).unwrap();

    let total: f64 = weighted.values().map(|&c| c as f64).sum();
    let mut vocab: Vec<(Vec<u8>, String, f32)> = weighted
        .iter()
        .filter(|(w, &c)| c >= 2.0 && !w.ends_with('্'))
        .filter_map(|(w, &c)| Some((tokenize(w)?, w.clone(), c)))
        // Single letters are mostly initials and list markers.
        .filter(|(u, w, _)| u.len() > 1 || matches!(w.as_str(), "ও" | "এ" | "ঐ" | "ই"))
        .collect();
    vocab.sort_by(|a, b| b.2.total_cmp(&a.2).then_with(|| a.1.cmp(&b.1)));
    vocab.truncate(VOCABULARY);
    let covered: f64 = vocab.iter().map(|w| w.2 as f64).sum();
    log(&format!(
        "lexicon: {} words, {:.2}% of text, rarest seen {:.1} times",
        vocab.len(),
        100.0 * covered / total,
        vocab.last().unwrap().2
    ));

    let sequences: Vec<Vec<u8>> = vocab.iter().map(|w| w.0.clone()).collect();
    let (labels, counts, order) = Trie::layout(&sequences);
    log(&format!("trie: {} nodes", labels.len()));
    let ids: HashMap<&str, u32> = order.iter().enumerate().map(|(id, &i)| (vocab[i].1.as_str(), id as u32)).collect();
    let unigram: Vec<f32> = order.iter().map(|&i| (vocab[i].2 as f64 / total) as f32).collect();
    let v = unigram.len() as u64;
    assert!(v + 2 < NONE);

    let grams = count_grams(&texts, &trusted, &ids);
    log("counted n-grams");
    let lm = language_model(grams, &unigram);
    log(&format!("{} bigrams, {} trigrams in {} contexts", lm.bigrams.len(), lm.trigrams.len(), lm.contexts.len()));

    let train = spelling::pairs(&data.join("aks/ben_train.json"));
    log(&format!("{} romanised pairs", train.len()));
    // Every human pair, and a sample of the mined ones.
    let (human, mined): (Vec<_>, Vec<_>) = train.into_iter().partition(|p| p.weight >= 1.0);
    let step = mined.len() / 150_000 + 1;
    let every: Vec<(String, Vec<u8>, String, f32)> =
        human.iter().chain(&mined).map(|p| (p.roman.clone(), p.units.clone(), p.bangla.clone(), p.weight)).collect();
    let shapes: Vec<Vec<u8>> = mined.iter().map(|p| p.units.clone()).collect();
    let pairs: Vec<_> = human.into_iter().chain(mined.into_iter().step_by(step)).collect();
    let channel = spelling::train(&pairs);
    log("trained channel");

    let mut w = Writer(MAGIC.to_vec());
    w.varint(channel.len() as u64);
    for row in &channel {
        w.varint(row.len() as u64);
        for (text, cost) in row {
            w.bytes(text);
            w.0.push(quantize(*cost));
        }
    }
    let sizes = |w: &Writer, what: &str| println!("  {what}: ends at {:.2} MB", w.0.len() as f64 / 1e6);
    w.bytes(&labels);
    w.bytes(&counts);
    w.bytes(&unigram.iter().map(|p| quantize(-p.ln())).collect::<Vec<_>>());
    sizes(&w, "lexicon");
    write_rows(&mut w, &lm.bigram_backoff, &lm.bigrams);
    sizes(&w, "bigrams");
    w.varint(lm.contexts.len() as u64);
    let mut last = 0;
    for &c in &lm.contexts {
        w.varint(c - last);
        last = c;
    }
    write_rows(&mut w, &lm.trigram_backoff, &lm.trigrams);
    sizes(&w, "trigrams");
    for (class, list) in SUFFIXES.iter().enumerate() {
        write_suffixes(&mut w, class, list, &vocab);
    }
    write_spelling(&mut w, &sequences, &shapes);
    sizes(&w, "spelling");
    let hidden: Vec<u32> = (0..v as u32)
        .filter(|&id| HIDDEN.iter().any(|h| vocab[order[id as usize]].1.contains(&units::normalize(h))))
        .collect();
    w.varint(hidden.len() as u64);
    let mut last = 0;
    for h in hidden {
        w.varint((h - last) as u64);
        last = h;
    }
    write_aliases(&mut w, &every, &channel, &ids);
    sizes(&w, "aliases");
    log("done");
    w.0
}

/// Trigram occurrences packed as (w2, w1, w3, source), sharded by w2.
fn count_grams(texts: &[String], trusted: &HashMap<String, u32>, ids: &HashMap<&str, u32>) -> Vec<Vec<u64>> {
    let v = ids.len() as u64;
    let mut shards: Vec<Vec<u64>> = vec![Vec::new(); THREADS * 4];
    for (source, ((_, _, clean), text)) in SOURCES.iter().zip(texts).enumerate() {
        let parts = parallel(&chunks(text), |chunk| {
            let mut out: Vec<Vec<u64>> = vec![Vec::new(); THREADS * 4];
            for line in chunk.lines().filter(|l| !held_out(l)) {
                let line = units::normalize(line);
                if !clean && !plausible(&line, trusted) {
                    continue;
                }
                let (mut w1, mut w2) = (NONE, v);
                for t in tokens(&line) {
                    let id = match t {
                        Token::Word(w) => ids.get(w).map_or(NONE, |&i| i as u64),
                        Token::Number => v + 1,
                        Token::Foreign => NONE,
                        Token::Stop => {
                            (w1, w2) = (NONE, v);
                            continue;
                        }
                    };
                    if w2 != NONE && id < v {
                        out[w2 as usize % (THREADS * 4)].push((w2 << 36 | w1 << 18 | id) << 3 | source as u64);
                    }
                    (w1, w2) = (w2, id);
                }
            }
            out
        });
        for p in parts {
            for (s, mut x) in shards.iter_mut().zip(p) {
                s.append(&mut x);
            }
        }
    }
    shards
}

struct LanguageModel {
    bigram_backoff: Vec<f32>,
    bigrams: BTreeMap<(u32, u32), f32>,
    /// prev2 << 32 | prev, sorted
    contexts: Vec<u64>,
    trigram_backoff: Vec<f32>,
    trigrams: BTreeMap<(u32, u32), f32>,
}

/// Absolute discounting, interpolated, then pruned with renormalised backoff.
fn language_model(shards: Vec<Vec<u64>>, unigram: &[f32]) -> LanguageModel {
    type Kept = Vec<(u32, f32)>;
    /// Discounted, interpolated probabilities of one context, pruned.
    fn row(counts: &[(u32, f32)], lower: &dyn Fn(u32) -> f32, gain: f32) -> (Kept, f32) {
        let total: f32 = counts.iter().map(|c| c.1).sum();
        let taken: f32 = counts.iter().map(|c| c.1.min(DISCOUNT)).sum();
        let lambda = taken / total;
        let mut kept = Vec::new();
        let (mut mass, mut lower_mass) = (0f64, 0f64);
        for &(w, c) in counts {
            let low = lower(w);
            let p = (c - DISCOUNT).max(0.0) / total + lambda * low;
            if c >= 2.5 && c * (p / (lambda * low)).ln() > gain {
                kept.push((w, p));
                mass += p as f64;
                lower_mass += low as f64;
            }
        }
        let backoff = ((1.0 - mass).max(1e-4) / (1.0 - lower_mass).max(1e-4)) as f32;
        (kept, backoff)
    }

    let done = parallel(&shards, |shard| {
        let mut grams = shard.clone();
        grams.sort_unstable();
        let mut out = Vec::new();
        for by_w2 in grams.chunk_by(|a, b| a >> 39 == b >> 39) {
            let w2 = (by_w2[0] >> 39) as u32;
            let mut two: IntMap<u32, f32> = IntMap::default();
            let mut three: Vec<(u64, Vec<(u32, f32)>)> = Vec::new();
            for by_w1 in by_w2.chunk_by(|a, b| a >> 21 == b >> 21) {
                let w1 = by_w1[0] >> 21 & NONE;
                let counts: Vec<(u32, f32)> = by_w1
                    .chunk_by(|a, b| a >> 3 == b >> 3)
                    .map(|same| {
                        let w3 = (same[0] >> 3 & NONE) as u32;
                        let c = same.iter().map(|g| SOURCES[(g & 7) as usize].1).sum::<f32>();
                        *two.entry(w3).or_default() += c;
                        (w3, c)
                    })
                    .collect();
                if w1 != NONE && counts.iter().any(|c| c.1 >= 2.5) {
                    three.push((w1, counts));
                }
            }
            let mut counts: Vec<(u32, f32)> = two.into_iter().collect();
            counts.sort_unstable_by_key(|c| c.0);
            let (kept, backoff) = row(&counts, &|w| unigram[w as usize], BIGRAM_GAIN);
            let known: IntMap<u32, f32> = kept.iter().copied().collect();
            let lower = |w: u32| known.get(&w).copied().unwrap_or(backoff * unigram[w as usize]);
            let three: Vec<_> = three
                .into_iter()
                .filter_map(|(w1, counts)| {
                    let (kept, backoff) = row(&counts, &lower, TRIGRAM_GAIN);
                    (!kept.is_empty()).then_some((w1 << 32 | w2 as u64, kept, backoff))
                })
                .collect();
            out.push((w2, kept, backoff, three));
        }
        out
    });

    let mut lm = LanguageModel {
        bigram_backoff: vec![1.0; unigram.len() + 2],
        bigrams: BTreeMap::new(),
        contexts: Vec::new(),
        trigram_backoff: Vec::new(),
        trigrams: BTreeMap::new(),
    };
    let mut trigram_rows = Vec::new();
    for (w2, kept, backoff, three) in done.into_iter().flatten() {
        lm.bigram_backoff[w2 as usize] = backoff;
        lm.bigrams.extend(kept.into_iter().map(|(w, p)| ((w2, w), p)));
        trigram_rows.extend(three);
    }
    trigram_rows.sort_by_key(|r| r.0);
    for (i, (ctx, kept, backoff)) in trigram_rows.into_iter().enumerate() {
        lm.contexts.push(ctx);
        lm.trigram_backoff.push(backoff);
        lm.trigrams.extend(kept.into_iter().map(|(w, p)| ((i as u32, w), p)));
    }
    lm
}

fn write_rows(w: &mut Writer, backoff: &[f32], grams: &BTreeMap<(u32, u32), f32>) {
    w.bytes(&backoff.iter().map(|b| quantize(-b.ln())).collect::<Vec<_>>());
    let mut body = Writer::default();
    for ctx in 0..backoff.len() as u32 {
        let row: Vec<_> = grams.range((ctx, 0)..=(ctx, u32::MAX)).collect();
        body.varint(row.len() as u64);
        let mut last = 0;
        for (&(_, word), p) in row {
            body.varint((word - last) as u64);
            body.0.push(quantize(-p.ln()));
            last = word;
        }
    }
    w.bytes(&body.0);
}

/// A suffix costs what it is worth in the lexicon: how often a known stem
/// carries it, compared with all the suffixed forms of known stems.
fn write_suffixes(w: &mut Writer, class: usize, list: &str, vocab: &[(Vec<u8>, String, f32)]) {
    let known: HashMap<&str, f32> = vocab.iter().map(|v| (v.1.as_str(), v.2)).collect();
    let suffixes: Vec<String> = list.split_whitespace().map(units::normalize).collect();
    let uses: Vec<f32> = suffixes
        .iter()
        .map(|s| {
            let carried: f32 = vocab
                .iter()
                .filter_map(|(_, word, count)| {
                    let stem = word.strip_suffix(s.as_str())?;
                    let last = *tokenize(stem)?.last()?;
                    (units::is_vowel_final(last) as usize == class && known.contains_key(stem)).then_some(*count)
                })
                .sum();
            carried + 10.0
        })
        .collect();
    let total: f32 = uses.iter().sum();
    // A suffix can start with a vowel sign, which no word can, so it is split
    // with a consonant in front.
    let split: Vec<Vec<u8>> = suffixes.iter().map(|s| tokenize(&format!("ক{s}")).expect(s)[1..].to_vec()).collect();
    let (labels, counts, order) = Trie::layout(&split);
    w.bytes(&labels);
    w.bytes(&counts);
    w.bytes(&order.iter().map(|&i| quantize(-(uses[i] / total).ln())).collect::<Vec<_>>());
}

/// Spellings that no sound-by-sound reading explains, mostly English ones:
/// "office" for অফিস, "university" for ইউনিভার্সিটি.
fn write_aliases(
    w: &mut Writer,
    pairs: &[(String, Vec<u8>, String, f32)],
    channel: &[Vec<(Vec<u8>, f32)>],
    ids: &HashMap<&str, u32>,
) {
    let rows = channel
        .iter()
        .map(|r| r.iter().map(|(text, cost)| Emission { text: text.clone(), cost: *cost }).collect())
        .collect();
    let channel = Channel::new(rows);
    let chunks: Vec<_> = pairs.chunks(4000).collect();
    let mut aliases: Vec<(&str, u32, u8)> = parallel(&chunks, |chunk| {
        chunk
            .iter()
            .filter(|(roman, ..)| (3..=24).contains(&roman.len()))
            .filter_map(|(roman, units, bangla, weight)| {
                let id = *ids.get(bangla.as_str())?;
                let sounded = channel.align(units, roman.len(), &channel.matches(roman.as_bytes())).0;
                let cost = if *weight >= 1.0 { ALIAS_COST } else { ALIAS_COST + 0.7 };
                (sounded > cost + 2.5).then_some((roman.as_str(), id, quantize(cost)))
            })
            .collect::<Vec<_>>()
    })
    .into_iter()
    .flatten()
    .collect();
    for entry in SHORTHAND.split(',') {
        let (roman, bangla) = entry.trim().split_once(' ').expect(entry);
        match ids.get(units::normalize(bangla).as_str()) {
            Some(&id) => aliases.push((roman, id, quantize(1.0))),
            None => println!("  shorthand {roman}: {bangla} is not in the lexicon"),
        }
    }
    // The cheapest entry of each kind first, so it is the one kept.
    aliases.sort_unstable();
    aliases.dedup_by_key(|a| (a.0, a.1));
    println!("  {} aliases", aliases.len());
    w.varint(aliases.len() as u64);
    let mut last = "";
    for (roman, id, cost) in aliases {
        let shared = roman.bytes().zip(last.bytes()).take_while(|(a, b)| a == b).count();
        w.varint(shared as u64);
        w.bytes(&roman.as_bytes()[shared..]);
        w.varint(id as u64);
        w.0.push(cost);
        last = roman;
    }
}

/// Unit n-grams over word shapes. Names and coinages follow the spelling of
/// words in general, not of frequent words, so each word counts about once.
fn write_spelling(w: &mut Writer, lexicon: &[Vec<u8>], mined: &[Vec<u8>]) {
    let mut counts: HashMap<Vec<u8>, f32> = HashMap::new();
    for word in lexicon.iter().chain(mined) {
        let mut s = vec![EDGE; 3];
        s.extend(word);
        s.push(EDGE);
        for end in 3..s.len() {
            for n in 1..=4 {
                *counts.entry(s[end + 1 - n..=end].to_vec()).or_default() += 1.0;
            }
        }
    }
    let mut totals: HashMap<Vec<u8>, (f32, f32)> = HashMap::new();
    for (g, c) in &counts {
        let t = totals.entry(g[..g.len() - 1].to_vec()).or_default();
        t.0 += c;
        t.1 += 1.0;
    }
    // Witten-Bell interpolation down to the single unit.
    fn p(g: &[u8], counts: &HashMap<Vec<u8>, f32>, totals: &HashMap<Vec<u8>, (f32, f32)>) -> f32 {
        if g.is_empty() {
            return 1.0 / 68.0;
        }
        let lower = p(&g[1..], counts, totals);
        match totals.get(&g[..g.len() - 1]) {
            Some((total, kinds)) => (counts.get(g).copied().unwrap_or(0.0) + kinds * lower) / (total + kinds),
            None => lower,
        }
    }
    let mut out: Vec<(u32, u8)> = counts
        .iter()
        .filter(|(g, &c)| c >= [1.0, 2.0, 5.0, 25.0][g.len() - 1])
        .map(|(g, _)| (spelling_key(g), quantize(-p(g, &counts, &totals).ln())))
        .collect();
    out.sort_unstable();
    println!("  {} spelling n-grams", out.len());
    w.varint(out.len() as u64);
    let mut last = 0;
    for (k, c) in out {
        w.varint((k - last) as u64);
        w.0.push(c);
        last = k;
    }
}
