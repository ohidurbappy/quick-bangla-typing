//! How often is the right word first, or in reach?

use crate::{parallel, spelling};
use bangla_core::text::{tokens, Token};
use bangla_core::{Engine, Kind, Weights};
use std::collections::HashMap;
use std::path::Path;
use std::time::Instant;

const SHOWN: usize = 7;

fn load(path: &str) -> Engine {
    let data = std::fs::read(path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let t = Instant::now();
    let e = Engine::new(&data).expect("not a model file");
    println!("loaded {} words in {:?}", e.model().word_count(), t.elapsed());
    e
}

pub fn show(model: &str, before: &str, roman: &str) {
    let e = load(model);
    let t = Instant::now();
    let list = e.suggest(before, roman, SHOWN);
    println!("{:?}", t.elapsed());
    for s in list {
        println!("{:7.2} {:?}\t{}", s.cost, s.kind, s.text);
    }
    println!("next: {:?}", e.predict(before, 6));
}

/// Type each line of a file, always taking the first suggestion.
pub fn type_out(model: &str, file: &str) {
    let e = load(model);
    for line in std::fs::read_to_string(file).expect("read phrases").lines() {
        let mut text = String::new();
        for w in line.split(' ') {
            text += &e.suggest(&text, w, SHOWN)[0].text;
            text.push(' ');
        }
        println!("{line}\n    {text}  → {:?}", e.predict(&text, 4));
    }
}

struct Case<'a> {
    before: String,
    typed: &'a str,
    want: &'a str,
}

fn report(name: &str, e: &Engine, cases: &[Case], show: bool) {
    let t = Instant::now();
    let chunks: Vec<&[Case]> = cases.chunks(50).collect();
    let ranks: Vec<Option<usize>> = parallel(&chunks, |c| {
        c.iter()
            .map(|c| {
                e.suggest(&c.before, c.typed, SHOWN)
                    .iter()
                    .filter(|s| s.kind != Kind::Completion || s.text == c.want)
                    .position(|s| s.text == c.want)
            })
            .collect::<Vec<_>>()
    })
    .into_iter()
    .flatten()
    .collect();
    let within =
        |k: usize| 100.0 * ranks.iter().filter(|r| r.is_some_and(|r| r < k)).count() as f64 / cases.len() as f64;
    println!(
        "{name:<28} n={:<6} first {:5.1}%  top3 {:5.1}%  top{SHOWN} {:5.1}%   ({:.2} ms each, one core)",
        cases.len(),
        within(1),
        within(3),
        within(SHOWN),
        t.elapsed().as_secs_f64() * 1e3 * crate::THREADS as f64 / cases.len() as f64
    );
    if show {
        for (c, _) in cases.iter().zip(&ranks).filter(|(_, r)| **r != Some(0)).step_by(cases.len() / 60 + 1).take(25) {
            let got: Vec<String> = e.suggest(&c.before, c.typed, 4).into_iter().map(|s| s.text).collect();
            println!("    {} -> {}   got {}", c.typed, c.want, got.join(" "));
        }
    }
}

/// The even test pairs are for reporting, the odd ones for tuning
/// (`TUNE=1`, optionally with `WEIGHTS=unknown,own,completion,per_missing`).
pub fn run(data: &Path, model: &str, show: bool) {
    let mut e = load(model);
    if let Ok(w) = std::env::var("WEIGHTS") {
        let w: Vec<f32> = w.split(',').map(|x| x.parse().expect("WEIGHTS")).collect();
        e.weights = Weights { unknown: w[0], own_word: w[1], completion: w[2], per_missing: w[3] };
    }
    let split = std::env::var("TUNE").is_ok() as usize;
    let test = spelling::pairs(&data.join("aks/ben_test.json"));
    let words: Vec<Case> = test
        .iter()
        .map(|p| Case { before: String::new(), typed: &p.roman, want: &p.bangla })
        .skip(split)
        .step_by(2)
        .collect();
    let (known, unknown): (Vec<_>, Vec<_>) = words.into_iter().partition(|c| e.knows(c.want));
    let list: Vec<&str> = known.iter().map(|c| c.want).collect();
    std::fs::write(data.join("known.txt"), list.join("\n")).unwrap();
    report("word alone, in lexicon", &e, &known, show);
    report("word alone, not in lexicon", &e, &unknown, show);

    // Running text the model never saw, typed the way someone else spelled
    // each word. Only words with a human romanisation can be tested.
    let valid = spelling::pairs(&data.join("aks/ben_valid.json"));
    let mut spellings: HashMap<&str, Vec<&str>> = HashMap::new();
    for p in test.iter().chain(valid.iter().filter(|p| p.weight == 1.0)) {
        spellings.entry(&p.bangla).or_default().push(&p.roman);
    }
    let dev = std::fs::read_to_string(data.join("dev.txt")).expect("dev.txt");
    let mut cases = Vec::new();
    for line in dev.lines() {
        for t in tokens(line) {
            let Token::Word(w) = t else { continue };
            if let Some((want, romans)) = spellings.get_key_value(w) {
                let at = w.as_ptr() as usize - line.as_ptr() as usize;
                cases.push(Case { before: line[..at].to_string(), typed: romans[cases.len() % romans.len()], want });
            }
        }
    }
    let step = cases.len() / 3000 + 1;
    let cases: Vec<Case> = cases.into_iter().skip(split * step / 2).step_by(step).collect();
    let blind: Vec<Case> = cases.iter().map(|c| Case { before: "x ".into(), typed: c.typed, want: c.want }).collect();
    report("in text, context hidden", &e, &blind, false);
    report("in text, with context", &e, &cases, show);

    // Next-word prediction, and typing half the word.
    let mut hits = [0; 2];
    for c in &cases {
        let p = e.predict(&c.before, 5);
        hits[0] += (p.first().is_some_and(|w| w == c.want)) as usize;
        hits[1] += p.iter().any(|w| w == c.want) as usize;
    }
    println!(
        "{:<28} n={:<6} first {:5.1}%  top5 {:5.1}%",
        "next word, nothing typed",
        cases.len(),
        100.0 * hits[0] as f64 / cases.len() as f64,
        100.0 * hits[1] as f64 / cases.len() as f64
    );
    let half: Vec<Case> = cases
        .iter()
        .filter(|c| c.typed.len() >= 5)
        .map(|c| Case { before: c.before.clone(), typed: &c.typed[..c.typed.len().div_ceil(2)], want: c.want })
        .collect();
    report("half typed, with context", &e, &half, false);
}
