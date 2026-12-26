use crate::channel::Matches;
use crate::decoder::{self, Lexical, LM_WEIGHT};
use crate::model::{Context, Model};
use crate::text::{self, Token};
use crate::trie::NONE;
use crate::user::User;
use crate::{numbers, rules, units};
use std::collections::HashMap;

/// Longest roman word worth decoding; past this it is transliterated as is.
const MAX_INPUT: usize = 40;
/// Different words `convert` remembers at once, about 4 KB each.
const MAX_MEMO: usize = 5000;
/// Spelling cost up to which a word of the user's own is what was typed.
const MAX_OWN: f32 = 12.0;
/// What a word may cost more than the best one if its first part speaks for it.
const MAX_JOIN: f32 = 4.0;
const YA_PHALA_R: &str = "র\u{200D}্য";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Matches what was typed.
    Match,
    /// Starts with what was typed.
    Completion,
    /// Spelled exactly as the fixed phonetic scheme says.
    Literal,
}

#[derive(Clone, Debug)]
pub struct Suggestion {
    pub text: String,
    pub kind: Kind,
    /// Lower is better. Only meaningful within one list.
    pub cost: f32,
}

pub struct Engine {
    model: Model,
    user: User,
    /// Public so the evaluation tool can tune them.
    pub weights: Weights,
}

#[derive(Clone, Copy)]
pub struct Weights {
    /// Added to a word that is not in the lexicon.
    pub unknown: f32,
    /// Language-model cost assumed for the user's own words.
    pub own_word: f32,
    /// Added to every completion, and again per missing unit.
    pub completion: f32,
    pub per_missing: f32,
}

impl Default for Weights {
    fn default() -> Self {
        Weights { unknown: 4.0, own_word: 9.0, completion: 1.0, per_missing: 0.6 }
    }
}

/// A word that accounts for all that was typed. What it costs in the end depends
/// on the words before it.
struct Candidate {
    text: String,
    spelling: f32,
    prior: Prior,
}

/// How a candidate is judged as a word.
enum Prior {
    /// A word of the lexicon, and the cost of the suffix added to it.
    Known(u32, f32),
    Cost(f32),
}

/// Candidates by what was typed, so that a text need not have a word decoded
/// each time it comes up.
type Memo = HashMap<String, Vec<Candidate>>;

impl Engine {
    /// `None` if the data is not a model this version understands.
    pub fn new(model: &[u8]) -> Option<Engine> {
        Some(Engine { model: Model::parse(model)?, user: User::default(), weights: Weights::default() })
    }

    pub fn model(&self) -> &Model {
        &self.model
    }

    /// Characters that extend the word being typed. Everything else ends it.
    pub fn is_word_char(c: char) -> bool {
        c.is_ascii_alphabetic() || c == '^' || c == '`'
    }

    /// Words for `typed`, best first, given the text to the left of it.
    ///
    /// The first entry is what space should commit; it is never a completion,
    /// so a finished word is never replaced by a longer one unasked.
    pub fn suggest(&self, before: &str, typed: &str, max: usize) -> Vec<Suggestion> {
        if typed.is_empty() || max == 0 {
            return Vec::new();
        }
        let inside = inside_word(before);
        let literal = literal(typed, inside);
        let Some(input) = decodable(typed) else {
            return vec![Suggestion { text: literal, kind: Kind::Literal, cost: 0.0 }];
        };
        let n = input.len();
        let previous = last_word(before);
        let ctx = self.context_after(before, previous.as_deref());
        let bonus = |w: &str| self.user.bonus(previous.as_deref(), typed, w);
        let matches = self.model.channel.matches(&input);
        let found = decoder::lexical(&self.model, &matches, n);

        let mut whole = Best::default();
        for c in self.candidates(typed, &matches, &found, n, inside) {
            let cost = self.cost(&c, ctx, previous.as_deref(), typed);
            whole.add(c.text, cost);
        }

        let mut longer = Best::default();
        let missing = |k: u32| self.weights.completion + self.weights.per_missing * k as f32;
        let followers = self.model.followers(ctx, 3000);
        for (w, c, extra) in decoder::completions(&self.model, &found, &followers, 24) {
            if self.model.is_hidden(w) {
                continue;
            }
            if let Some(text) = begun_well(self.model.words.word_text(w), inside) {
                let cost = c + LM_WEIGHT * self.model.cost(ctx, w) + missing(extra) - bonus(&text);
                longer.add(text, cost);
            }
        }
        for (text, word) in self.user.own_words() {
            let (full, begun) = self.model.channel.align(word, n, &matches);
            if full >= MAX_OWN && begun < 8.0 {
                longer.add(text.to_string(), begun + LM_WEIGHT * self.weights.own_word - bonus(text) + missing(2));
            }
        }

        let mut whole = whole.into_sorted(Kind::Match);
        // Hopeless matches are noise, however few there are.
        if let Some(best) = whole.first().map(|s| s.cost) {
            whole.retain(|s| s.cost < best + 9.0);
        }
        let mut out = whole;
        let first = if out.is_empty() { None } else { Some(out.remove(0)) };
        out.extend(longer.into_sorted(Kind::Completion));
        out.sort_by(|a, b| a.cost.total_cmp(&b.cost));
        out.splice(0..0, first);
        let mut seen: Vec<String> = Vec::new();
        out.retain(|s| {
            let fresh = !seen.contains(&s.text);
            seen.push(s.text.clone());
            fresh
        });
        out.truncate(max);

        // The literal spelling is always reachable, but not instead of the best.
        match out.iter().position(|s| s.text == literal) {
            Some(i) => out[i].kind = Kind::Literal,
            None if max == 1 && !out.is_empty() => {}
            None => {
                let cost = out.last().map_or(0.0, |s| s.cost);
                out.truncate(max.saturating_sub(1));
                out.push(Suggestion { text: literal, kind: Kind::Literal, cost });
            }
        }
        out
    }

    /// All that `typed` can stand for in full, in no particular order.
    fn candidates(&self, typed: &str, m: &Matches, found: &Lexical, n: usize, inside: bool) -> Vec<Candidate> {
        let mut out = Vec::new();
        let mut add = |text: String, spelling: f32, prior: Prior| {
            out.extend(begun_well(text, inside).map(|text| Candidate { text, spelling, prior }));
        };
        for (w, c) in found.words.iter().copied().chain(self.model.aliases(typed)) {
            add(self.model.words.word_text(w), c, Prior::Known(w, 0.0));
        }
        for &(stem, class, suffix, c) in &found.compounds {
            let s = &self.model.suffixes[class];
            let text = self.model.words.word_text(stem) + &s.trie.word_text(suffix);
            add(text, c, Prior::Known(stem, s.cost[suffix as usize]));
        }
        // More than are wanted, in case some begin with a reph.
        let invented = decoder::invent(&self.model, m, n, 8).into_iter().map(|(w, c)| (units::detokenize(&w), c));
        for (text, c) in invented.filter_map(|(w, c)| Some((begun_well(w, inside)?, c))).take(4) {
            add(text, c, Prior::Cost(self.weights.unknown));
        }
        for (text, word) in self.user.own_words() {
            let (full, _) = self.model.channel.align(word, n, m);
            if full < MAX_OWN {
                add(text.to_string(), full, Prior::Cost(LM_WEIGHT * self.weights.own_word));
            }
        }
        out
    }

    fn cost(&self, c: &Candidate, ctx: Context, previous: Option<&str>, typed: &str) -> f32 {
        let word = match c.prior {
            Prior::Known(w, suffix) => LM_WEIGHT * (self.model.cost(ctx, w) + suffix),
            Prior::Cost(cost) => cost,
        };
        c.spelling + word - self.user.bonus(previous, typed, &c.text)
    }

    /// The first of `suggest`, for much less work.
    fn best(&self, memo: &mut Memo, before: &str, typed: &str) -> String {
        self.best_of(memo, before, typed, |_| true)
            .map_or_else(|| literal(typed, inside_word(before)), |(_, text)| text)
    }

    /// The best of the words that pass the test, and its cost.
    fn best_of(
        &self,
        memo: &mut Memo,
        before: &str,
        typed: &str,
        fits: impl Fn(&str) -> bool,
    ) -> Option<(f32, String)> {
        let inside = inside_word(before);
        let read = || {
            let Some(input) = decodable(typed) else { return Vec::new() };
            let matches = self.model.channel.matches(&input);
            let found = decoder::lexical(&self.model, &matches, input.len());
            self.candidates(typed, &matches, &found, input.len(), inside)
        };
        let fresh;
        let candidates = if inside {
            fresh = read();
            &fresh
        } else {
            if !memo.contains_key(typed) {
                if memo.len() >= MAX_MEMO {
                    memo.clear();
                }
                memo.insert(typed.to_string(), read());
            }
            &memo[typed]
        };
        let previous = last_word(before);
        let ctx = self.context_after(before, previous.as_deref());
        candidates
            .iter()
            .filter(|c| fits(&c.text))
            .map(|c| (self.cost(c, ctx, previous.as_deref(), typed), &c.text))
            .min_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(b.1)))
            .map(|(cost, text)| (cost, text.clone()))
    }

    /// Likely next words, before anything is typed.
    pub fn predict(&self, before: &str, max: usize) -> Vec<String> {
        let previous = last_word(before);
        let ctx = self.context_after(before, previous.as_deref());
        let mut out: Vec<String> = Vec::new();
        if let Some(previous) = previous {
            let own = self.user.followers(&previous);
            out.extend(own.iter().take(max.div_ceil(2)).map(|(w, _)| w.to_string()));
        }
        for (w, _) in self.model.followers(ctx, max * 3) {
            if out.len() >= max {
                break;
            }
            let text = begun_well(self.model.words.word_text(w), false);
            out.extend(text.filter(|t| !self.model.is_hidden(w) && !out.contains(t)));
        }
        out.truncate(max);
        out
    }

    /// Whole text at once: the best word for every roman one, each judged by the
    /// words before it, and Bangla digits and punctuation. Text that is already
    /// Bangla stays as it is.
    pub fn convert(&self, text: &str) -> String {
        let mut out = String::with_capacity(text.len() * 3);
        let mut memo = Memo::new();
        let mut rest = text;
        while let Some(c) = rest.chars().next() {
            let end = rest.find(|c| !Self::is_word_char(c)).unwrap_or(rest.len());
            if end > 0 {
                out += &self.best(&mut memo, &out, &rest[..end]);
                rest = &rest[end..];
                continue;
            }
            rest = &rest[c.len_utf8()..];
            // The digit of an emoji
            if c.is_ascii_digit() && numbers::keycap(rest) > 0 {
                out.push(c);
                continue;
            }
            let previous = out.chars().next_back();
            if rules::is_dots(previous, c) {
                out.pop();
                out.push('.');
            }
            out.push(rules::punctuation(previous, c));
        }
        out
    }

    /// Like `convert`, for text that was not typed with this keyboard in mind.
    ///
    /// Addresses, file names, @names, #tags, codes such as SSC2020, emoticons,
    /// abbreviations in capitals and single letters that are no words in chats stay
    /// as they are, and so does everything around words that are Bangla already. A
    /// capital that only begins a sentence or a name does not choose a letter.
    pub fn convert_prose(&self, text: &str) -> String {
        match self.convert_part(text) {
            (_, false) => text.to_string(),
            (converted, true) => converted,
        }
    }

    /// `convert_prose` for a text that is converted piece by piece, and whether there
    /// was a word to convert. If no piece has one, the text is to stay as it is: only
    /// its digits and punctuation differ.
    pub fn convert_part(&self, text: &str) -> (String, bool) {
        let manner = Manner::of(text);
        let mut memo = Memo::new();
        let mut out = String::with_capacity(text.len() * 3);
        // Whether the latest word of this line was Bangla before we came.
        let mut bangla = first_letter_is_bangla(text);
        let mut sentence_start = true;
        let mut changed = false;
        let mut at = 0;
        while let Some(c) = text[at..].chars().next() {
            let (done, rest) = text.split_at(at);
            let prev = done.chars().next_back();
            let inside = prev.is_some_and(|p| p.is_ascii_alphanumeric());
            let (title, same) = if inside {
                (None, 0)
            } else {
                let same = untouchable(rest, manner.capitals);
                (title(rest), if same > 0 { same } else { label(done, rest, sentence_start) })
            };
            if let Some((word, len)) = title {
                out += word;
                at += len;
                bangla = false;
                sentence_start = false;
                changed = true;
            } else if same > 0 {
                out += &rest[..same];
                at += same;
                sentence_start = false;
            } else if is_digit(c) {
                let mut number = number(rest);
                // An emoji, to which the last digit belongs
                let ascii = rest[..number].ends_with(|c: char| c.is_ascii_digit());
                let keycap = if ascii { numbers::keycap(&rest[number..]) } else { 0 };
                number -= (keycap > 0) as usize;
                let digits = &rest[..number];
                out.extend(digits.chars().map(|c| if bangla { c } else { rules::punctuation(Some('0'), c) }));
                if keycap > 0 {
                    out += &rest[number..][..1 + keycap];
                    number += 1 + keycap;
                }
                at += number;
                sentence_start = false;
            } else if c.is_ascii_alphabetic() {
                let mut len = letters(rest);
                let typed = manner.spelled(&rest[..len], sentence_start);
                if &rest[..len] == "i" && !sentence_start && !is_english_i(&rest[len..]) {
                    // tumi i bolo
                    out += "ই";
                } else if let Some((word, more)) = fixed_word(done, &rest[..len], &rest[len..]) {
                    out += word;
                    len += more;
                    if let Some((ending, more)) = fixed_ending(word, &rest[len..]) {
                        out += ending;
                        len += more;
                    }
                } else if typed == "ta" && self.is_thing_before(&out) && !is_answer(done, &rest[len..]) {
                    // dui ta boi, file ta dao
                    out += "টা";
                } else if let Some((word, more)) = self.with_apostrophe(&mut memo, &out, &typed, &rest[len..]) {
                    out += &word;
                    len += more;
                } else if manner.capitals && !typed.contains(VOWELS) && self.model.aliases(&typed).next().is_none() {
                    out += &rest[..len];
                } else {
                    // The engine reads "mobile koto" as mobile court.
                    let how_much = |w: &str| matches!(w, "কত" | "কতো");
                    let koto = if typed == "koto" { self.best_of(&mut memo, &out, &typed, how_much) } else { None };
                    out += &koto.map_or_else(|| self.best(&mut memo, &out, &typed), |(_, word)| word);
                }
                at += len;
                bangla = false;
                sentence_start = false;
                changed = true;
            } else {
                at += c.len_utf8();
                out.push(if c == '.' && !bangla && ends_sentence(done, &rest[1..]) { '।' } else { c });
                match c {
                    '\n' => bangla = first_letter_is_bangla(&rest[1..]),
                    _ if text::is_bangla(c) => bangla = true,
                    _ => {}
                }
                sentence_start = match c {
                    '.' | '?' | '!' | '।' | '\n' => true,
                    _ => sentence_start && !c.is_alphanumeric(),
                };
            }
        }
        // Without a roman word there was nothing to convert, whatever the digits.
        (out, changed)
    }

    /// A word that goes on after an apostrophe, as in "Rahim'er", if the two parts
    /// make one word: its text, and the length of what follows `typed`.
    fn with_apostrophe(&self, memo: &mut Memo, before: &str, typed: &str, after: &str) -> Option<(String, usize)> {
        let mark = after.chars().next().filter(|&c| is_apostrophe(c))?.len_utf8();
        let ending = &after[mark..][..letters(&after[mark..])];
        if ending.is_empty() {
            return None;
        }
        let stem = self.best(memo, before, typed);
        let whole = format!("{typed}{}", ending.to_ascii_lowercase());
        let (cost, word) = self.best_of(memo, before, &whole, |w| w.len() > stem.len() && w.starts_with(&stem))?;
        let (least, _) = self.best_of(memo, before, &whole, |_| true)?;
        (cost < least + MAX_JOIN).then_some((word, mark + ending.len()))
    }

    /// Whether the ta in "file ta" is টা and not তা, by the word before it: the
    /// dictionary has ফাইলটা, but no জানিটা.
    fn is_thing_before(&self, before: &str) -> bool {
        let Some(word) = before.strip_suffix(' ').filter(|b| inside_word(b)).and_then(last_word) else { return false };
        numbers::is_word(&word)
            || EVERYDAY.iter().any(|x| x.1 == word)
            || !NO_THINGS.contains(&&*word) && self.knows(&(word + "টা"))
    }

    /// Record that `word` was committed for `typed` after `before`.
    pub fn learn(&mut self, before: &str, typed: &str, word: &str) {
        let word = units::normalize(word);
        let Some(u) = units::tokenize(&word) else { return };
        let known = self.word_id(&word).is_some();
        self.user.learn(last_word(before).as_deref(), typed, &word, (!known).then_some(u));
    }

    pub fn forget(&mut self, word: &str) {
        self.user.forget(&units::normalize(word));
    }

    pub fn export_user(&self) -> String {
        self.user.export()
    }

    pub fn import_user(&mut self, data: &str) {
        // Earlier versions offered র্যাব and even র্গ্যাল, so those may have been learned.
        let data = units::normalize(data);
        let sound = |line: &&str| !line.split('\t').any(units::starts_with_reph);
        let lines: Vec<&str> = data.lines().filter(sound).collect();
        self.user =
            User::import(&lines.join("\n"), |w| if self.word_id(w).is_some() { None } else { units::tokenize(w) });
    }

    pub fn context(&self, before: &str) -> Context {
        self.context_after(before, last_word(before).as_deref())
    }

    /// `previous` is the last word of `before`.
    fn context_after(&self, before: &str, previous: Option<&str>) -> Context {
        let mut ctx = self.model.context(before);
        if let Some(w) = previous.filter(|w| w.starts_with(YA_PHALA_R)) {
            ctx.prev = self.word_id(w).unwrap_or(NONE);
        }
        ctx
    }

    pub fn knows(&self, word: &str) -> bool {
        self.word_id(&units::normalize(word)).is_some()
    }

    /// The lexicon has র‍্যাব also, and some such words only, with a reph. This is
    /// the entry that knows more about the word.
    fn word_id(&self, word: &str) -> Option<u32> {
        let words = &self.model.words;
        let mut ids = [words.word_id(word), None];
        if word.starts_with(YA_PHALA_R) {
            let mut with_reph = units::tokenize(word)?;
            with_reph[1] = units::YA_PHALA;
            ids[1] = words.find(&with_reph).map(|n| words.word[n as usize]).filter(|&w| w != NONE);
        }
        ids.into_iter().flatten().min_by(|&a, &b| self.model.unigram(a).total_cmp(&self.model.unigram(b)))
    }
}

/// The letters of `typed`, unless there are none, too many, or anything else.
fn decodable(typed: &str) -> Option<Vec<u8>> {
    let input: Vec<u8> = typed.bytes().filter(|&b| b != b'`').collect();
    let fits = (1..=MAX_INPUT).contains(&input.len()) && typed.chars().all(Engine::is_word_char);
    fits.then_some(input)
}

/// Whether what is typed next goes on with a Bangla word.
fn inside_word(before: &str) -> bool {
    before.chars().next_back().is_some_and(text::is_bangla)
}

/// A candidate as it should be written, or `None` if it begins with a reph for
/// which there is no better reading.
fn begun_well(word: String, inside: bool) -> Option<String> {
    if inside || !units::starts_with_reph(&word) {
        return Some(word);
    }
    Some(units::normalize(&word)).filter(|w| !units::starts_with_reph(w))
}

/// What the fixed scheme says.
fn literal(typed: &str, inside: bool) -> String {
    let text = rules::transliterate(typed);
    begun_well(text.clone(), inside).unwrap_or_else(|| text.replacen('্', "", 1))
}

/// The word before the caret, if the sentence has one.
fn last_word(before: &str) -> Option<String> {
    let mut from = before.len().saturating_sub(120);
    while !before.is_char_boundary(from) {
        from += 1;
    }
    match text::tokens(&units::normalize(&before[from..])).last()? {
        Token::Word(w) => Some(w.to_string()),
        _ => None,
    }
}

/// Keeps the cheapest cost per text.
#[derive(Default)]
struct Best(HashMap<String, f32>);

impl Best {
    fn add(&mut self, text: String, cost: f32) {
        let c = self.0.entry(text).or_insert(cost);
        *c = c.min(cost);
    }

    fn into_sorted(self, kind: Kind) -> Vec<Suggestion> {
        let mut v: Vec<Suggestion> = self.0.into_iter().map(|(text, cost)| Suggestion { text, kind, cost }).collect();
        // Ties by text, so the order never depends on hashing.
        v.sort_by(|a, b| a.cost.total_cmp(&b.cost).then_with(|| a.text.cmp(&b.text)));
        v
    }
}

// ---- text by others: see `Engine::convert_prose` ----

const VOWELS: [char; 5] = ['a', 'e', 'i', 'o', 'u'];

/// Ends of names on the web that are no words of Bangla, whatever comes before.
const SITES: &[&str] = &["com", "net", "org", "edu", "gov", "info", "biz", "bd", "io", "xyz", "dev"];
/// These could be words ("jabo.to dekhi"), so they need a path as well.
const SITES_WITH_PATH: &[&str] = &[
    "ai", "app", "be", "blog", "cc", "co", "fm", "gg", "gl", "id", "in", "is", "link", "live", "ly", "me", "news",
    "online", "page", "pk", "shop", "site", "so", "store", "to", "tv", "uk", "us",
];
const FILES: &[&str] = &[
    "7z", "aac", "apk", "avi", "bmp", "cpp", "css", "csv", "dll", "doc", "docx", "epub", "exe", "flac", "gif", "gz",
    "heic", "htm", "html", "iso", "jpeg", "jpg", "js", "json", "m4a", "mkv", "mov", "mp3", "mp4", "odt", "ogg", "pdf",
    "php", "png", "ppt", "pptx", "psd", "py", "rar", "rtf", "sql", "srt", "svg", "tif", "ttf", "txt", "wav", "webm",
    "webp", "xls", "xlsx", "xml", "zip",
];
/// Before a name, or with a full stop that ends no sentence.
const TITLES: &[(&str, &str)] = &[
    ("mr", "মি."),
    ("mrs", "মিসেস"),
    ("ms", "মিস"),
    ("md", "মো."),
    ("mst", "মোছা."),
    // ডা. or ড.: only the writer knows.
    ("dr", "Dr."),
    ("prof", "প্রফেসর"),
    ("engr", "ইঞ্জিনিয়ার"),
];
/// After a number.
const MEASURES: &[(&str, &str)] = &[
    ("am", "এএম"),
    ("pm", "পিএম"),
    ("min", "মিনিট"),
    ("minute", "মিনিট"),
    ("kg", "কেজি"),
    ("gm", "গ্রাম"),
    ("km", "কিমি"),
    ("cm", "সেমি"),
    ("mm", "মিমি"),
    ("ml", "মিলি"),
    ("mg", "মিগ্রা"),
    ("ltr", "লিটার"),
    ("gb", "জিবি"),
    ("mb", "এমবি"),
    ("pc", "পিস"),
    ("pcs", "পিস"),
    ("lac", "লাখ"),
    ("cr", "কোটি"),
    ("te", "তে"),
];

/// Words that are everywhere in chats and sales posts, that the engine takes for
/// others, and that mean nothing else in roman letters: "sale" and "nice" are
/// missing because of সালে and নিচে.
const EVERYDAY: &[(&str, &str)] = &[
    ("i", "আই"),
    ("ok", "ওকে"),
    ("love", "লাভ"),
    ("haha", "হাহা"),
    ("call", "কল"),
    ("price", "প্রাইস"),
    ("size", "সাইজ"),
    ("time", "টাইম"),
    ("available", "এভেইলেবল"),
    ("blood", "ব্লাড"),
    ("bus", "বাস"),
    ("busy", "বিজি"),
    ("bye", "বাই"),
    ("cash", "ক্যাশ"),
    ("code", "কোড"),
    ("color", "কালার"),
    ("design", "ডিজাইন"),
    ("exam", "এক্সাম"),
    ("job", "জব"),
    ("life", "লাইফ"),
    ("like", "লাইক"),
    ("live", "লাইভ"),
    ("mobile", "মোবাইল"),
    ("msg", "মেসেজ"),
    ("online", "অনলাইন"),
    ("page", "পেজ"),
    ("phone", "ফোন"),
    ("pic", "পিক"),
    ("quality", "কোয়ালিটি"),
    ("share", "শেয়ার"),
    ("update", "আপডেট"),
    ("walaikum", "ওয়ালাইকুম"),
    ("whatsapp", "হোয়াটসঅ্যাপ"),
];
/// English that shows that the i before it is English too.
const AFTER_I: &[&str] = &[
    "also", "am", "can", "did", "do", "dont", "feel", "go", "got", "hate", "have", "hope", "just", "know", "like",
    "love", "mean", "miss", "need", "never", "really", "said", "think", "wanna", "want", "was", "will", "wish",
];
/// After these, ta is a word by itself, though সেটা and the like exist.
const NO_THINGS: &[&str] =
    &["সে", "যে", "ও", "না", "বা", "আমার", "তোমার", "অনেক", "কিছু", "যেমন", "কারণ", "হচ্ছে", "নয়", "সত্য", "ভুল", "দরকার"];
/// "ki hocche ta jani": তা is what was asked, if one of these comes before it...
const ASKING: &[&str] =
    &["ja", "kar", "ke", "kemon", "keno", "ki", "kibhabe", "kivabe", "kobe", "kon", "kothay", "koto", "koy"];
/// ...and the word after it begins like one of these.
const KNOWING: &[&str] = &["bol", "bujh", "jan", "likh", "mani", "mone"];
/// After "20 tar", if the number is no hour.
const THAN: &[&str] = &["beshi", "besi", "kom", "moddhe", "niche", "upore"];
/// After the English no.
const NONE_OF: &[&str] =
    &["ac", "available", "cancel", "extra", "less", "more", "network", "problem", "tension", "thanks"];
/// Capitals that chats use as words: আর, কে, ও. Others only name something.
const CHAT: &[u8] = b"AEGIKORU";
/// After these, the others name something too.
const LETTERED: &[&str] =
    &["block", "blok", "flat", "grade", "group", "hepatitis", "option", "plan", "section", "team", "vitamin"];
/// Letters by name: e-mail, T-shirt, x-ray, U-turn.
const PREFIXES: &[(&str, &str)] = &[("e", "ই"), ("t", "টি"), ("x", "এক্স"), ("u", "ইউ")];
/// What has a number, in "road no 5" and "mobile no den".
const NUMBERED: &[&str] = &[
    "acc", "account", "bari", "basa", "bill", "bkash", "bus", "card", "contact", "flat", "holding", "house", "imo",
    "invoice", "mobile", "nagad", "nid", "order", "passport", "phn", "phone", "plot", "road", "rocket", "roll", "room",
    "seat", "sector", "serial", "sim", "ward", "whatsapp",
];
/// Not all of these are single letters with points, as M.B.B.S. is.
const DEGREES: &[&str] = &[
    "b.arch", "b.com", "b.ed", "b.eng", "b.pharm", "b.sc", "b.tech", "d.phil", "d.sc", "ll.b", "ll.m", "m.com", "m.ed",
    "m.eng", "m.pharm", "m.phil", "m.sc", "m.tech", "ph.d", "phd",
];
/// Digits of the number of a list item, at most.
const MAX_ITEM: usize = 12;

/// What the capitals of a text are for.
struct Manner {
    /// It is written in capitals throughout.
    capitals: bool,
    /// Capitals choose letters, as in "baRi": the writer knows the fixed scheme.
    scheme: bool,
}

impl Manner {
    fn of(text: &str) -> Manner {
        let mut manner = Manner { capitals: false, scheme: false };
        let mut small = false;
        // Addresses, codes and names of files say nothing about the rest.
        for chunk in text.split_whitespace().filter(|c| !c.contains(['@', '#', '/', '\\', '_']) && address(c) == 0) {
            if chunk.contains(text::is_bangla) {
                small = true;
            }
            for word in chunk.split(|c: char| !c.is_ascii_alphanumeric()) {
                let b = word.as_bytes();
                if b.is_empty() || b.iter().any(u8::is_ascii_digit) || is_laugh(word) {
                    continue;
                }
                manner.capitals |= b.len() > 1 && b.iter().all(u8::is_ascii_uppercase);
                small |= b.iter().any(u8::is_ascii_lowercase);
                manner.scheme |= !is_brand(word)
                    && b[1..].iter().any(|c| b"TDNSRIOU".contains(c))
                    && !b.iter().all(u8::is_ascii_uppercase);
            }
        }
        manner.capitals &= !small;
        manner
    }

    /// A word without the capitals that are mere habit.
    fn spelled(&self, word: &str, sentence_start: bool) -> String {
        if !self.scheme {
            word.to_ascii_lowercase()
        } else if sentence_start {
            word[..1].to_ascii_lowercase() + &word[1..]
        } else {
            word.to_string()
        }
    }
}

fn is_laugh(word: &str) -> bool {
    word.eq_ignore_ascii_case("xd")
}

/// YouTube, iPhone
fn is_brand(word: &str) -> bool {
    let b = word.as_bytes();
    let inner = b.iter().skip(1).any(u8::is_ascii_uppercase);
    inner && (b[0].is_ascii_uppercase() || matches!(b[0], b'e' | b'i') && b[1].is_ascii_uppercase())
}

fn is_apostrophe(c: char) -> bool {
    matches!(c, '\'' | '’')
}

/// Length of the beginning of `s` made of characters like this.
fn run(s: &str, like: impl Fn(char) -> bool) -> usize {
    s.find(|c| !like(c)).unwrap_or(s.len())
}

/// Length of the roman word at the start of `s`. The signs of the fixed scheme
/// count where it has a use for them, but not in "ha^_^", 'x^2' or `quotes`.
fn letters(s: &str) -> usize {
    let b = s.as_bytes();
    let letter = |i: usize| b.get(i).is_some_and(u8::is_ascii_alphabetic);
    let sign = |i: usize| match b.get(i) {
        Some(b'^') => !b.get(i + 1).is_some_and(|c| c.is_ascii_digit() || b"^_".contains(c)),
        Some(b'`') => letter(i + 1),
        _ => false,
    };
    let mut n = 0;
    while letter(n) || n > 0 && sign(n) {
        n += 1;
    }
    if n > 0 && matches!(b[n - 1], b't' | b'T') && s[n..].starts_with("``") {
        n += 2;
    }
    n
}

fn is_digit(c: char) -> bool {
    c.is_ascii_digit() || ('০'..='৯').contains(&c)
}

/// Length of the number at the start of `s`, with what divides its digits.
fn number(s: &str) -> usize {
    let mut n = run(s, is_digit);
    while n > 0 && s[n..].starts_with(['.', ',', ':']) && s[n + 1..].starts_with(is_digit) {
        n += 1 + run(&s[n + 1..], is_digit);
    }
    n
}

fn first_letter_is_bangla(text: &str) -> bool {
    text.lines().next().and_then(|line| line.chars().find(|c| c.is_alphabetic())).is_some_and(text::is_bangla)
}

/// Whether a full stop between these is a danda.
fn ends_sentence(done: &str, rest: &str) -> bool {
    match (done.chars().next_back(), rest.chars().next()) {
        // Of a row of dots, or no end of anything: .5
        (Some('.'), _) | (_, Some('.')) => false,
        (None | Some(' ' | '\t' | '\n'), Some(c)) if is_digit(c) => false,
        // The number of an item in a list
        (Some(c), _) if c.is_numeric() => {
            let back = || done.chars().rev();
            let number = back().take(MAX_ITEM).take_while(|&c| c.is_numeric() || c == '.').count();
            let before = back().skip(number).find(|c| !matches!(c, ' ' | '\t'));
            number == MAX_ITEM || !matches!(before, None | Some('\n'))
        }
        _ => true,
    }
}

/// Mr. at the start of `s`, and the length it has there.
fn title(s: &str) -> Option<(&'static str, usize)> {
    let n = letters(s);
    let (_, text) = TITLES.iter().find(|t| t.0.eq_ignore_ascii_case(&s[..n]))?;
    let after = &s[n..];
    let capital = |s: &str| s.starts_with(|c: char| c.is_ascii_uppercase());
    let dot = after.starts_with('.') && !after.starts_with("..");
    // "Md Rahim" too, but not "dr dekhabo"
    let named = capital(s) && after.strip_prefix(' ').is_some_and(capital);
    ((dot || named) && address(s) == 0).then_some((*text, n + dot as usize))
}

/// Words that the engine cannot get right by itself, and the length of `after`
/// that they take up.
fn fixed_word(done: &str, word: &str, after: &str) -> Option<(&'static str, usize)> {
    let lower = word.to_ascii_lowercase();
    let find = |list: &[(&str, &'static str)]| list.iter().find(|x| x.0 == lower).map(|x| x.1);
    let near = done.strip_suffix(' ').unwrap_or(done);
    let counted = near.ends_with(char::is_numeric);
    let glued = done.ends_with(|c| is_apostrophe(c) || c == '-');

    // These two are nothing else: "tk/kg", "koyta pcs".
    if counted || matches!(&*lower, "kg" | "pcs") {
        if let Some(measure) = find(MEASURES) {
            return Some((measure, 0));
        }
    }
    if is_prefix(&lower, after) {
        return find(PREFIXES).map(|name| (name, 0));
    }

    // Tk. 500, no 5, no: 5, 5 no. ward, house no. B-12
    let numbered = || NUMBERED.contains(&&*last_letters(done.trim_end_matches(' ')).to_ascii_lowercase());
    let dot = after.starts_with('.') as usize;
    let next = after[dot..].trim_start_matches(' ');
    let number = next.strip_prefix([':', '#', '-', '+']).unwrap_or(next).trim_start_matches(' ').starts_with(is_digit);
    let named = || {
        // "road 5 no. tumi" has its number, and ends there.
        counted && next.starts_with(char::is_alphabetic) && !has_number(before_number(near))
            || numbered() && code(next, false) > 0
    };
    let next_word = next[..run(next, |c| !c.is_whitespace() && !",.!?।".contains(c))].to_ascii_lowercase();
    let used = if number || dot > 0 && lower == "no" && named() { dot } else { 0 };
    let spaced = used > 0 && next.len() + 1 == after.len();
    match &*lower {
        "tk" => Some((if spaced { "টাকা " } else { "টাকা" }, used)),
        "no" if NONE_OF.contains(&&*next_word) => Some(("নো", 0)),
        // Marks in an exam
        "no" if counted && ["pai", "pab", "pey"].iter().any(|x| next_word.starts_with(x)) => Some(("নম্বর", 0)),
        "no" if number || counted || numbered() => Some((if spaced { "নং " } else { "নং" }, used)),
        "no" => Some(("নো", 0)),
        // Endings: BNP'r, ami-i, 7i, boi-ta
        "r" if glued => Some(("র", 0)),
        "i" if glued || done.ends_with(char::is_numeric) => Some(("ই", 0)),
        "ta" if glued || last_letters(near).eq_ignore_ascii_case("no") => Some(("টা", 0)),
        "tar" if counted && (near.len() == done.len() || is_hour(near) || THAN.contains(&&*next_word)) => {
            Some(("টার", 0))
        }
        "a" if is_to_z(after) => Some(("এ টু জেড", 5)),
        // Who, yes, and you as the engine writes "you"
        "k" => Some(("কে", 0)),
        "g" => Some(("জি", 0)),
        "u" => Some(("ইউ", 0)),
        _ if inside_word(done) => None,
        _ => find(EVERYDAY).map(|word| (word, 0)),
    }
}

/// The ending after an apostrophe, as in "phone'er", in the form that `word` needs,
/// and the length of both.
fn fixed_ending(word: &str, after: &str) -> Option<(&'static str, usize)> {
    let mark = after.chars().next().filter(|&c| is_apostrophe(c))?.len_utf8();
    let ending = &after[mark..][..letters(&after[mark..])];
    let consonant = word.ends_with(|c| ('ক'..='হ').contains(&c) || c == '\u{09BC}');
    let text = match &*ending.to_ascii_lowercase() {
        "r" | "er" if consonant => "ের",
        "r" | "er" => "র",
        "e" | "te" if consonant => "ে",
        "e" | "te" => "তে",
        "ta" => "টা",
        "tar" => "টার",
        "ke" => "কে",
        _ => return None,
    };
    Some((text, mark + ending.len()))
}

/// Whether the number that `s` ends with is an hour: "5 tar somoy", but not
/// "class 5 tar bon".
fn is_hour(s: &str) -> bool {
    let before = before_number(s);
    let number = numbers::english_digits(&s[before.len()..]);
    // 15:00, but 5 and 10.30
    (number.contains(':') || number.parse().is_ok_and(|n: f32| (1.0..13.0).contains(&n))) && !has_number(before)
}

/// `s` without the number that it ends with.
fn before_number(s: &str) -> &str {
    s.trim_end_matches(|c| is_digit(c) || matches!(c, '.' | ':'))
}

/// Whether a number after this belongs to it: "road", "class"
fn has_number(s: &str) -> bool {
    let what = last_letters(s.trim_end_matches(' ')).to_ascii_lowercase();
    matches!(&*what, "class" | "no") || NUMBERED.contains(&&*what)
}

/// Whether the ta between these is the তা of "ki hocche ta jani na".
fn is_answer(done: &str, after: &str) -> bool {
    let next = after.trim_start_matches(' ');
    let next = next[..letters(next)].to_ascii_lowercase();
    KNOWING.iter().any(|x| next.starts_with(x))
        && done
            .rsplit([' ', '\n'])
            .take(12)
            .take_while(|w| !w.ends_with(['.', '?', '!', '।']))
            .any(|w| ASKING.contains(&&*w.to_ascii_lowercase()))
}

/// Whether `word` is the letter in e-mail or T-shirt.
fn is_prefix(word: &str, after: &str) -> bool {
    PREFIXES.iter().any(|x| x.0 == word) && after.starts_with('-') && letters(&after[1..]) > 2
}

/// The rest of "A to Z"
fn is_to_z(after: &str) -> bool {
    after.get(..5).is_some_and(|s| s.eq_ignore_ascii_case(" to z")) && letters(&after[4..]) == 1
}

/// Whether what follows shows that a small i in a sentence is not ই.
fn is_english_i(after: &str) -> bool {
    let next = after.trim_start_matches(' ');
    contraction(next) > 0 || AFTER_I.contains(&&*next[..letters(next)].to_ascii_lowercase())
}

/// The roman word that `s` ends with.
fn last_letters(s: &str) -> &str {
    &s[s.trim_end_matches(|c: char| c.is_ascii_alphabetic()).len()..]
}

/// Length of a letter at the start of `s` that names something and is no word: a
/// blood group, a choice, Block-C, vitamin D. 0 if it is none.
fn label(done: &str, s: &str, sentence_start: bool) -> usize {
    let n = letters(s);
    if !(1..=4).contains(&n) {
        return 0;
    }
    let (word, after) = (s[..n].to_ascii_lowercase(), &s[n..]);
    let capital = s.as_bytes()[0].is_ascii_uppercase();
    if is_prefix(&word, after) || is_to_z(after) {
        return 0;
    }

    // C) and ii), but not "(tumi o)"
    let choice = if n > 1 {
        word.bytes().all(|b| b"ivx".contains(&b))
    } else {
        capital || b"abcdefghij".contains(&s.as_bytes()[0])
    };
    if after.starts_with(')') && choice {
        let open = !done.ends_with('(') && done.rfind(['(', ')', '\n']).is_some_and(|i| done[i..].starts_with('('));
        if !open {
            return n;
        }
    }

    // What comes after it, unless that belongs to the next word
    let sign = after.chars().next().filter(|_| !after.chars().nth(1).is_some_and(char::is_alphanumeric));
    // No word is written "b" or "ab".
    let group = matches!(&*word, "b" | "ab");
    let next = after.trim_start_matches([' ', '(']);
    let factor = |list: &[&str]| list.iter().any(|x| next.get(..x.len()).is_some_and(|s| s.eq_ignore_ascii_case(x)));
    if group && (factor(&["positive", "negative"]) || matches!(sign, Some('+' | '-')) || is_lettered(done, b'B'))
        || matches!(&*word, "a" | "b" | "ab" | "o") && factor(&["+ve", "-ve"])
        || word == "ve" && done.ends_with(['+', '-'])
        || n == 1 && sign == Some('+')
        || capital && matches!(&*word, "a" | "o") && sign == Some('-')
    {
        return n;
    }
    if n > 1 {
        return 0;
    }

    // Q. and A: with their marks
    if matches!(sign, Some('.' | ':')) && !after[1..].starts_with('.') {
        let line_start = || matches!(done.trim_end_matches([' ', '\t']).chars().next_back(), None | Some('\n'));
        if capital && sentence_start && "abcdeq".contains(&word) || "abcdq".contains(&word) && line_start() {
            return 2;
        }
    }
    // Block-A, A/C, and "A, B", but not "R tumi" or "ami-O"
    let joined = done.ends_with('/') || done.ends_with('-') && word == "a";
    let other = after.trim_start_matches([' ', ',', '&', '+', '-', '/']);
    let listed = other.starts_with(|c: char| c.is_ascii_uppercase())
        && letters(other) == 1
        && !after[..after.len() - other.len()].trim_matches(' ').is_empty();
    let letter = s.as_bytes()[0];
    (capital && (joined || listed || !CHAT.contains(&letter) || is_lettered(done, letter))) as usize
}

/// Whether what follows is the letter of something: "Block K", "group: O", and the
/// K of "vitamin A, D, K". In "team K jitbe" it is কে.
fn is_lettered(done: &str, letter: u8) -> bool {
    let trim = |s: &str| s.trim_end_matches([' ', ':', '-']).len();
    let mut name = &done[..trim(done)];
    // No list is longer.
    for _ in 0..9 {
        let Some(list) = name.strip_suffix(',').filter(|l| last_letters(l).len() == 1) else { break };
        name = &list[..trim(&list[..list.len() - 1])];
    }
    let name = last_letters(name).to_ascii_lowercase();
    LETTERED.contains(&&*name)
        && (!b"IKRU".contains(&letter) || matches!(&*name, "block" | "blok" | "hepatitis" | "vitamin"))
}

/// Length of what must stay as it is at the start of `s`, where a word could
/// begin, or 0.
fn untouchable(s: &str, all_capitals: bool) -> usize {
    let b = s.as_bytes();
    if b[0].is_ascii_alphanumeric() || s.starts_with(['.', '\\']) || s.starts_with(text::is_bangla) {
        let n = address(s).max(dotted(s)).max(code(s, all_capitals)).max(contraction(s));
        if n > 0 {
            return n;
        }
    }
    let name = |c: char| c.is_alphanumeric() || c == '_' || text::is_bangla(c);
    match b[0] {
        b'@' if s[1..].starts_with(|c: char| c.is_alphabetic() || c == '_') => {
            1 + s[1..][..run(&s[1..], |c| name(c) || c == '.')].trim_end_matches('.').len()
        }
        b'#' => {
            let tag = &s[1..][..run(&s[1..], name)];
            if tag.contains(|c: char| c.is_alphabetic()) {
                1 + tag.len()
            } else {
                0
            }
        }
        b':' | b';' | b'=' | b'<' => emoticon(s),
        _ => 0,
    }
}

/// :D ;P :-) :'D =D :v <3 and the like
fn emoticon(s: &str) -> usize {
    if s.starts_with("<3") {
        return 2;
    }
    let nose = 1 + s[1..].chars().next().filter(|&c| c == '-' || is_apostrophe(c)).map_or(0, char::len_utf8);
    // "= 5" could be written "=5".
    let mouths = if s.starts_with('=') { "DPp" } else { "DPpOoVv3" };
    let Some(mouth) = s[nose..].chars().next().filter(|&c| mouths.contains(c)) else { return 0 };
    let n = nose + run(&s[nose..], |c| c == mouth);
    if s[n..].starts_with(|c: char| c.is_alphanumeric()) {
        0
    } else {
        n
    }
}

/// don't, I'm, you're: English beyond doubt
fn contraction(s: &str) -> usize {
    let n = letters(s);
    let Some(mark) = s[n..].chars().next().filter(|&c| n > 0 && is_apostrophe(c)) else { return 0 };
    let rest = &s[n + mark.len_utf8()..];
    let ending = &rest[..letters(rest)];
    let is = |list: &[&str], s: &str| list.iter().any(|x| x.eq_ignore_ascii_case(s));
    let sure = is(&["t", "m", "ll", "ve", "d"], ending) || is(&["re"], ending) && is(&["you", "we", "they"], &s[..n]);
    if sure {
        s.len() - rest.len() + ending.len()
    } else {
        0
    }
}

/// a.m., e.g., A.K.M., Ph.D., and the S. of "S. Alam"
fn dotted(s: &str) -> usize {
    let b = s.as_bytes();
    // "B. Sc." too
    let degree = |d: &&str| {
        let mut n = 0;
        for c in d.bytes() {
            n += (n > 0 && b[n - 1] == b'.' && b.get(n) == Some(&b' ')) as usize;
            if !b.get(n)?.eq_ignore_ascii_case(&c) {
                return None;
            }
            n += 1;
        }
        let ended = !b.get(n).is_some_and(u8::is_ascii_alphanumeric);
        ended.then_some(n + (d.contains('.') && b.get(n) == Some(&b'.')) as usize)
    };
    if let Some(n) = DEGREES.iter().find_map(degree) {
        return n;
    }
    let letter = |i: usize| b.get(i).is_some_and(u8::is_ascii_alphabetic);
    let (mut n, mut count) = (0, 0);
    while letter(n) && b.get(n + 1) == Some(&b'.') {
        n += 2;
        count += 1;
    }
    if letter(n) && !b.get(n + 1).is_some_and(u8::is_ascii_alphanumeric) {
        n += 1;
        count += 1;
    }
    let initial = n == 2
        && b[0].is_ascii_uppercase()
        && s[2..].trim_start_matches(' ').starts_with(|c: char| c.is_ascii_uppercase());
    if count > 1 || initial {
        n
    } else {
        0
    }
}

/// SSC, COVID-19, PDFs, mp3, v2.0, user_name, 2nd, 5GB, 10k
fn code(s: &str, all_capitals: bool) -> usize {
    let alnum = |c: char| c.is_ascii_alphanumeric();
    let n = run(s, alnum);
    let name = s[..run(s, |c| alnum(c) || c == '_')].trim_end_matches('_').len();
    if name > n {
        return name;
    }
    let abbreviation = |w: &str| w.len() > 1 && !all_capitals && w.bytes().all(|b| b.is_ascii_uppercase());
    let has_digit = |w: &str| w.bytes().any(|b| b.is_ascii_digit());
    let digits = number(s);
    if digits > 0 {
        let unit = &s[digits..][..run(&s[digits..], alnum)];
        let is = |list: &[&str]| list.iter().any(|x| x.eq_ignore_ascii_case(unit));
        // 5i and 5e are Bangla endings.
        let latin = is(&["st", "nd", "rd", "th"]) || unit.len() == 1 && !is(&["i", "e", "o", "r"]);
        return if latin || abbreviation(unit) || has_digit(unit) { digits + unit.len() } else { 0 };
    }
    let word = &s[..n];
    let (capitals, ending) = word.split_at(run(word, |c| c.is_ascii_uppercase()));
    let plural = capitals.len() > 2 && !all_capitals && ending.bytes().all(|b| b.is_ascii_lowercase());
    let numbered = s[n..].strip_prefix('-').is_some_and(|s| s.starts_with(|c: char| c.is_ascii_digit()));
    let model = numbered && n > 0 && ending.is_empty();
    if !(abbreviation(word) || plural || model || has_digit(word) || is_laugh(word)) {
        0
    } else if numbered {
        n + 1 + run(&s[n + 1..], alnum)
    } else {
        n - 1 + number(&s[n - 1..]).max(1)
    }
}

/// Web and mail addresses, names of files, and paths.
fn address(s: &str) -> usize {
    // Up to a space, without the punctuation of the sentence around it.
    let whole = || {
        let mut s = &s[..run(s, |c| !c.is_whitespace() && !"<>\"“”।".contains(c))];
        while let Some(c) = s.chars().next_back() {
            if !(".,;:!?'’*]}…".contains(c) || c == ')' && !s.contains('(')) {
                break;
            }
            s = &s[..s.len() - c.len_utf8()];
        }
        s.len()
    };
    // No name is longer, and a text without spaces must not be searched again
    // and again.
    let mut near = s.len().min(300);
    while !s.is_char_boundary(near) {
        near -= 1;
    }
    let near = &s[..near];
    let scheme = run(near, |c| c.is_ascii_alphanumeric() || "+-.".contains(c));
    let begins = |with: &str| near.get(..with.len()).is_some_and(|s| s.eq_ignore_ascii_case(with));
    let drive = near.as_bytes()[0].is_ascii_alphabetic() && near[1..].starts_with(":\\");
    if scheme > 0 && near[scheme..].starts_with("://") || begins("www.") || begins("mailto:") || begins("\\\\") || drive
    {
        return whole();
    }

    let user = run(near, |c| c.is_ascii_alphanumeric() || "._%+-".contains(c));
    if let Some(host) =
        near[user..].strip_prefix('@').filter(|h| user > 0 && h.starts_with(|c: char| c.is_ascii_alphabetic()))
    {
        let host = host[..run(host, |c| c.is_ascii_alphanumeric() || ".-".contains(c))].trim_end_matches(['.', '-']);
        // gmail.com-e
        let last = host.rfind('.').unwrap_or(host.len());
        return user + 1 + last + run(&host[last..], |c| c != '-');
    }

    let name = run(near, |c| c.is_alphanumeric() || text::is_bangla(c) || ".-_/\\~".contains(c));
    for (dot, _) in near[..name].match_indices('.') {
        let end = dot + 1 + run(&near[dot + 1..], |c| c.is_ascii_alphanumeric());
        let (stem, rest) = (&near[..dot], &near[end..]);
        let label = near[dot + 1..end].to_ascii_lowercase();
        let more =
            |mark: char| rest.strip_prefix(mark).is_some_and(|r| r.starts_with(|c: char| c.is_ascii_alphanumeric()));
        if more('.') {
            continue;
        }
        if FILES.contains(&&*label) {
            return end;
        }
        let host = !stem.is_empty() && stem.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-');
        let national = label.len() == 2
            && stem.rsplit_once('.').is_some_and(|(_, s)| matches!(s, "co" | "com" | "ac" | "gov" | "edu" | "org"));
        if host && (SITES.contains(&&*label) || national || SITES_WITH_PATH.contains(&&*label) && more('/')) {
            return if rest.starts_with(['/', '?', '#']) || more(':') { whole() } else { end };
        }
    }
    0
}
