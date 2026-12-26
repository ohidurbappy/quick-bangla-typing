//! What takes too long for the thread of the window: everything that needs the
//! language model.

use super::flaws::{self, Row};
use crate::MODEL;
use bangla_core::{clean, Engine};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};

pub enum Job {
    /// Takes the place of an earlier one that is not done yet.
    Banglish(String),
    /// Goes first, since it takes next to no time.
    Flaws(String),
}

/// The answers to jobs of one kind come in the order of the jobs, but there may
/// be none to a `Banglish` that was replaced.
#[derive(Debug, PartialEq, Eq)]
pub enum Done {
    /// Percent of the latest `Banglish`.
    Progress(usize),
    /// With the text it was made from.
    Banglish {
        from: String,
        to: String,
    },
    Flaws {
        text: String,
        rows: Vec<Row>,
    },
}

/// Ends when it is dropped, after at most one piece of text.
pub struct Worker {
    jobs: Sender<Job>,
    pub done: Receiver<Done>,
}

impl Worker {
    /// `learned` gives the words learned so far; `wake` says that there is
    /// something in `done`.
    pub fn start(learned: impl Fn() -> String + Send + 'static, wake: impl Fn() + Send + 'static) -> Worker {
        let (jobs, inbox) = mpsc::channel();
        let (outbox, done) = mpsc::channel();
        std::thread::spawn(move || {
            let tell = |done| {
                if outbox.send(done).is_ok() {
                    wake();
                }
            };
            run(&inbox, &learned, &tell);
        });
        Worker { jobs, done }
    }

    pub fn send(&self, job: Job) {
        let _ = self.jobs.send(job);
    }
}

fn run(inbox: &Receiver<Job>, learned: &dyn Fn() -> String, tell: &dyn Fn(Done)) {
    let Ok(mut job) = inbox.recv() else { return };
    // The other engine is busy with the keyboard.
    let mut engine = Engine::new(MODEL).expect("the built-in model is valid");
    let mut known = String::new();
    loop {
        let next = match job {
            Job::Flaws(text) => {
                find_flaws(&engine, text, tell);
                None
            }
            Job::Banglish(text) => {
                // They may have changed, or been forgotten, since the last time.
                let now = learned();
                if now != known {
                    engine.import_user(&now);
                    known = now;
                }
                match convert(&engine, text, inbox, tell) {
                    Ok(next) => next,
                    Err(Closed) => return,
                }
            }
        };
        job = match next.map_or_else(|| inbox.recv(), Ok) {
            Ok(job) => job,
            Err(_) => return,
        };
    }
}

struct Closed;

/// Convert piece by piece. Returns the job that takes the place of this one.
fn convert(engine: &Engine, text: String, inbox: &Receiver<Job>, tell: &dyn Fn(Done)) -> Result<Option<Job>, Closed> {
    let mut to = String::new();
    let mut at = 0;
    let mut told = 0;
    let mut changed = false;
    while at < text.len() {
        loop {
            match inbox.try_recv() {
                Ok(Job::Flaws(other)) => find_flaws(engine, other, tell),
                Ok(newer) => return Ok(Some(newer)),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return Err(Closed),
            }
        }
        let end = at + first_piece(&text[at..]);
        let (part, any) = engine.convert_part(&text[at..end]);
        to += &part;
        changed |= any;
        at = end;
        let percent = at * 100 / text.len();
        if percent > told && at < text.len() {
            told = percent;
            tell(Done::Progress(percent));
        }
    }
    let to = if changed { to } else { text.clone() };
    tell(Done::Banglish { from: text, to });
    Ok(None)
}

fn find_flaws(engine: &Engine, text: String, tell: &dyn Fn(Done)) {
    let rows = flaws::rows(&text, clean::find(&text, &|w| engine.knows(w)));
    tell(Done::Flaws { text, rows });
}

/// A piece has at least this many bytes: work for about a tenth of a second.
const PIECE: usize = 1500;

/// The length of the first of the pieces that a text is converted in. It ends
/// with a line, or else with a sentence. Where nobody has put a full stop for
/// very long, a space has to do.
fn first_piece(text: &str) -> usize {
    if text.len() <= PIECE * 3 / 2 {
        return text.len();
    }
    let boundary = |mut at: usize| {
        while !text.is_char_boundary(at) {
            at += 1;
        }
        at
    };
    let wanted = boundary(PIECE);
    let longest = boundary((2 * PIECE).min(text.len()));
    let window = &text[wanted..longest];
    if let Some(i) = window.find('\n') {
        return wanted + i + 1;
    }
    let mut ended = false;
    for (i, c) in window.char_indices() {
        match c {
            '.' => ended = !is_abbreviation(&text[..wanted + i]),
            '!' | '?' | '।' | '॥' => ended = true,
            '"' | '\'' | '”' | '’' | ')' | ']' => {}
            c if c.is_whitespace() && ended => return wanted + i + c.len_utf8(),
            _ => ended = false,
        }
    }
    let space = |c: char| c.is_whitespace();
    let after = |i: usize| i + text[i..].chars().next().map_or(0, char::len_utf8);
    match text[..longest].rfind(space) {
        Some(i) => after(i),
        None => text[longest..].find(space).map_or(text.len(), |i| after(longest + i)),
    }
}

/// What follows tells the engine how to read S. Alam, Tk. 500 and road no. 5.
fn is_abbreviation(before: &str) -> bool {
    let word = &before[before.trim_end_matches(|c: char| c.is_ascii_alphabetic()).len()..];
    word.len() == 1 || word.eq_ignore_ascii_case("tk") || word.eq_ignore_ascii_case("no")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pieces(mut text: &str) -> Vec<&str> {
        let mut all = Vec::new();
        while !text.is_empty() {
            let (piece, rest) = text.split_at(first_piece(text));
            assert!(!piece.is_empty());
            all.push(piece);
            text = rest;
        }
        all
    }

    #[test]
    fn pieces_end_where_a_reader_would_pause() {
        let lines = "ami valo achi\r\n".repeat(1000);
        assert!(pieces(&lines).iter().all(|p| p.ends_with("achi\r\n") && p.len() <= 2 * PIECE));
        let sentences = "ami valo achi. tumi kemon acho? ".repeat(500);
        assert!(pieces(&sentences).iter().all(|p| p.ends_with(". ") || p.ends_with("? ")));
        let words = "ami tumi আমরা ".repeat(1000);
        let cut = pieces(&words);
        assert!(cut.len() > 5 && cut.iter().all(|p| p.ends_with(' ') && p.len() <= 2 * PIECE + 4));
        for text in [lines, sentences, words, "আ".repeat(9000), format!("{} b", "a".repeat(9000)), "a b".into()] {
            assert_eq!(pieces(&text).concat(), text);
        }
        assert_eq!(pieces(&format!("{} b", "a".repeat(9000))).len(), 2);
        assert!(pieces("").is_empty());
    }

    #[test]
    fn pieces_do_not_change_the_result() {
        let engine = Engine::new(MODEL).unwrap();
        let (jobs, inbox) = mpsc::channel();
        let check = |text: String| {
            let to = std::cell::RefCell::new(None);
            let tell = |done| {
                if let Done::Banglish { to: result, .. } = done {
                    *to.borrow_mut() = Some(result);
                }
            };
            assert!(pieces(&text).len() > 1);
            assert!(convert(&engine, text.clone(), &inbox, &tell).is_ok());
            assert_eq!(to.into_inner().unwrap(), engine.convert_prose(&text));
        };
        let filler = "ami valo achi, ".repeat(100);
        let after = "ami valo achi ".repeat(150);
        for part in ["dam Tk. 500 matro", "road no. 5 e", "5 no. ward", "sir S. Alam", "tini B. Sc. pas"] {
            check(format!("{filler}{part} {after}"));
        }
        // A list of numbers in Banglish, and numbers alone.
        let numbers = "01711-123456\r\n".repeat(400);
        check(format!("amar number gulo:\r\n{numbers}egulo save koro 5 ta"));
        check(numbers);
        drop(jobs);
    }

    #[test]
    fn the_latest_text_wins() {
        let worker = Worker::start(String::new, || {});
        let long = "ami tomake bhalobashi. ".repeat(2000);
        worker.send(Job::Banglish(long));
        assert!(matches!(worker.done.recv().unwrap(), Done::Progress(_)));
        // Does not wait for the long one.
        worker.send(Job::Flaws("বড\u{9BC}".into()));
        let mut progress = 0;
        loop {
            match worker.done.recv().unwrap() {
                Done::Progress(percent) => progress = percent,
                Done::Flaws { text, rows } => {
                    assert_eq!((text.as_str(), rows.len()), ("বড\u{9BC}", 1));
                    break;
                }
                other => panic!("{other:?}"),
            }
        }
        assert!(progress < 100);
        worker.send(Job::Banglish("ami valo achi.".into()));
        let done = worker.done.iter().find(|d| !matches!(d, Done::Progress(_))).unwrap();
        assert_eq!(done, Done::Banglish { from: "ami valo achi.".into(), to: "আমি ভালো আছি।".into() });
        worker.send(Job::Banglish(String::new()));
        assert_eq!(worker.done.recv().unwrap(), Done::Banglish { from: String::new(), to: String::new() });
    }

    #[test]
    fn follows_what_is_learned() {
        let mut engine = Engine::new(MODEL).unwrap();
        engine.learn("", "bhalobashi", "ভালবাসি");
        let words = std::sync::Arc::new(std::sync::Mutex::new(engine.export_user()));
        let shared = words.clone();
        let worker = Worker::start(move || shared.lock().unwrap().clone(), || {});
        let convert = || {
            worker.send(Job::Banglish("bhalobashi".into()));
            match worker.done.recv().unwrap() {
                Done::Banglish { to, .. } => to,
                other => panic!("{other:?}"),
            }
        };
        assert_eq!(convert(), "ভালবাসি");
        words.lock().unwrap().clear();
        assert_eq!(convert(), "ভালোবাসি");
    }
}
