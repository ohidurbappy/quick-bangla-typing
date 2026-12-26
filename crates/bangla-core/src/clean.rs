//! Finding what is wrong with the characters of a Bangla text, as opposed to
//! its spelling.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Why {
    /// A letter written as two characters: য + ় for য়. Looks the same.
    Letter,
    /// A character that cannot be seen, and is useless or the wrong one.
    Invisible,
    /// A vowel sign that is doubled, misplaced, or stands for a letter: অ + া.
    Sign,
    /// ত্ for ৎ.
    KhandaTa,
    /// A colon for ঃ.
    Visarga,
    /// | or ৷ for ।.
    Danda,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edit {
    /// The bytes to replace.
    pub start: usize,
    pub end: usize,
    pub to: String,
    pub why: Why,
    /// Right whatever the text means. The others are for the user to judge.
    pub sure: bool,
}

/// Drawn like a danda, but it is a fraction of the taka.
const NOT_DANDA: char = '\u{09F7}';
const NUKTA: char = '\u{09BC}';
const HASANTA: char = '\u{09CD}';
const ZWNJ: char = '\u{200C}';
const ZWJ: char = '\u{200D}';

/// Longer runs of letters are not words, and trying them out takes time.
const LONGEST_WORD: usize = 200;

/// Digits and the taka sign too.
fn is_bangla(c: char) -> bool {
    ('\u{0980}'..='\u{09FE}').contains(&c)
}

fn is_letter(c: char) -> bool {
    matches!(c, '\u{0985}'..='\u{09B9}' | 'ৎ' | '\u{09DC}'..='\u{09E1}' | '\u{09F0}' | '\u{09F1}')
}

fn is_consonant(c: char) -> bool {
    is_letter(c) && c >= 'ক' && !matches!(c, '\u{09E0}' | '\u{09E1}')
}

/// What is written on a letter: nukta, vowel signs, hasanta, ঁ ং ঃ.
fn is_mark(c: char) -> bool {
    matches!(c, '\u{0981}'..='\u{0983}' | NUKTA | '\u{09BE}'..=HASANTA | '\u{09D7}' | '\u{09E2}' | '\u{09E3}')
}

fn is_attached(c: char) -> bool {
    is_mark(c) || is_joiner(c) || is_junk(c)
}

fn is_joiner(c: char) -> bool {
    c == ZWNJ || c == ZWJ
}

/// Zero-width space, byte order mark and soft hyphen say nothing in Bangla.
fn is_junk(c: char) -> bool {
    matches!(c, '\u{200B}' | '\u{FEFF}' | '\u{00AD}')
}

/// Persian, emoji and the like, where a joiner may belong to the other side.
fn is_foreign(c: char) -> bool {
    c >= '\u{0300}'
        && !is_bangla(c)
        && !c.is_whitespace()
        && !matches!(c, '।' | '॥' | '\u{2010}'..='\u{205E}')
        && !is_joiner(c)
        && !is_junk(c)
}

fn with_nukta(c: char) -> Option<char> {
    Some(match c {
        'ড' | '\u{09DC}' => '\u{09DC}',
        'ঢ' | '\u{09DD}' => '\u{09DD}',
        'য' | '\u{09DF}' => '\u{09DF}',
        'ব' => 'র',
        _ => return None,
    })
}

/// Before these ত্ is part of a conjunct, as in যত্ন.
fn joins_ta(next: char) -> bool {
    matches!(next, 'ত' | 'থ' | 'ন' | 'ব' | 'ম' | 'য' | 'র' | 'ল')
}

/// Something in the current word that is wrong if `to` makes a known word of it.
struct Doubt {
    /// Where it is in the cleaned word, and in the text.
    at: usize,
    start: usize,
    len: usize,
    to: &'static str,
    why: Why,
}

struct Finder<'a> {
    text: &'a str,
    /// With the byte offsets, and a line break at the end.
    chars: Vec<(usize, char)>,
    known: &'a dyn Fn(&str) -> bool,
    edits: Vec<Edit>,
    /// The current word as it will be after the sure edits.
    word: String,
    doubts: Vec<Doubt>,
    /// Marks of the current letter, each with the joiner before it.
    marks: Vec<(Option<char>, char)>,
}

/// What to change, in order and without overlaps. `known` tells whether
/// something is a word (in the form `units::normalize` gives).
pub fn find(text: &str, known: &dyn Fn(&str) -> bool) -> Vec<Edit> {
    let chars = text.char_indices().chain([(text.len(), '\n')]).collect();
    let mut f =
        Finder { text, chars, known, edits: Vec::new(), word: String::new(), doubts: Vec::new(), marks: Vec::new() };
    let mut i = 0;
    // A colon with the word before it, and whether the line has a single bar.
    let mut colon: Option<(usize, String)> = None;
    let mut one_bar = f.has_one_bar(0);
    while i < f.chars.len() - 1 {
        let (at, c) = f.chars[i];
        if c == NOT_DANDA {
            // Part of an amount in old accounts, so not after a digit.
            if f.text[..at].trim_end_matches([' ', '\u{A0}']).ends_with(|c| is_letter(c) || is_mark(c)) {
                f.edits
                    .push(Edit { start: at, end: at + c.len_utf8(), to: "।".into(), why: Why::Danda, sure: false });
            }
            colon = None;
            i += 1;
            continue;
        }
        if is_bangla(c) || is_joiner(c) || is_junk(c) {
            i = f.word(i);
            if let Some((at, mut left)) = colon.take() {
                left.push('ঃ');
                left += &f.word;
                if f.word.starts_with(is_letter) && left.len() <= LONGEST_WORD && known(&left) {
                    f.edits.push(Edit { start: at, end: at + 1, to: "ঃ".into(), why: Why::Visarga, sure: false });
                }
            }
            let (at, c) = f.chars[i];
            if c == ':' && f.word.starts_with(is_letter) && !f.word.ends_with([HASANTA, ZWJ, 'ঃ']) {
                colon = Some((at, std::mem::take(&mut f.word)));
                i += 1;
            }
            continue;
        }
        colon = None;
        i += 1;
        if c == '\n' {
            one_bar = f.has_one_bar(i);
        } else if c == '|' && one_bar && f.ends_sentence(i - 1) {
            f.edits.push(Edit { start: at, end: at + 1, to: "।".into(), why: Why::Danda, sure: false });
        }
    }
    // Doubts are settled at the end of a word, after its sure edits.
    f.edits.sort_by_key(|e| e.start);
    f.edits
}

impl Finder<'_> {
    fn at(&self, i: usize) -> char {
        self.chars[i].1
    }

    /// The first position from `i` on where `is` does not hold. It must not
    /// hold for a line break.
    fn skip(&self, i: usize, is: impl Fn(char) -> bool) -> usize {
        i + self.chars[i..].iter().take_while(|&&(_, c)| is(c)).count()
    }

    fn has_one_bar(&self, i: usize) -> bool {
        self.chars[i..].iter().take_while(|&&(_, c)| c != '\n').filter(|&&(_, c)| c == '|').count() == 1
    }

    /// Whether the bar at `i` stands where a danda would. With a space before
    /// it and more text behind it, it is a separator, as in a page title.
    fn ends_sentence(&self, i: usize) -> bool {
        let space = |c: char| c.is_whitespace() && c != '\n';
        let next = self.skip(i + 1, space);
        let before = self.text[..self.chars[i].0].trim_end_matches(|c| is_joiner(c) || is_junk(c));
        let after_word = |s: &str| s.ends_with(|c| is_letter(c) || is_mark(c));
        if self.at(next) == '\n' {
            after_word(before.trim_end_matches(space))
        } else {
            after_word(before) && next > i + 1 && is_letter(self.at(next))
        }
    }

    /// Go through the word at `i`, or the invisible characters if there is
    /// none, and return where it ends. A digit is a word of its own.
    fn word(&mut self, mut i: usize) -> usize {
        self.word.clear();
        self.doubts.clear();
        let first = self.skip(i, |c| is_joiner(c) || is_junk(c));
        if !is_bangla(self.at(first)) {
            return first;
        }
        if first > i {
            let foreign = i > 0 && is_foreign(self.at(i - 1));
            let kept: String = self.chars[i..first].iter().map(|c| c.1).filter(|&c| foreign && is_joiner(c)).collect();
            self.replace(i, first, &kept, Why::Invisible);
            i = first;
        }
        loop {
            let c = self.at(i);
            i = self.letter(i);
            if !is_letter(c) || !is_letter(self.at(i)) {
                break;
            }
        }
        if self.word.len() <= LONGEST_WORD {
            self.settle_doubts();
        }
        i
    }

    /// Clean the letter at `i` with everything written on it, and return where
    /// that ends.
    fn letter(&mut self, i: usize) -> usize {
        let first = self.at(i);
        let marks_from = if is_mark(first) { i } else { i + 1 };
        let end = self.skip(marks_from, is_attached);
        let next = self.at(end);
        let (letter, joiner, mut why) = self.read_marks(first, marks_from, end);

        let at = self.word.len();
        let bare_ta = letter == 'ত' && matches!(self.marks[..], [(_, HASANTA)]);
        // There is ভর্ৎসনা, but no ন্ৎ.
        let can_be_khanda_ta = bare_ta && (!self.word.ends_with(HASANTA) || self.word.ends_with("র্"));
        if can_be_khanda_ta && joiner == Some(ZWJ) {
            // How ৎ was written before it had a character of its own.
            self.word.push('ৎ');
            why = Why::KhandaTa;
        } else {
            if marks_from > i {
                self.word.push(letter);
            }
            let ya =
                next == 'য' && !self.chars[end + 1..].iter().take_while(|c| is_attached(c.1)).any(|c| c.1 == NUKTA);
            self.write_marks(letter, first == 'ব', joiner, next, ya);
        }

        let start = self.chars[i].0;
        let len = self.word.len() - at;
        if self.word[at..] != self.text[start..self.chars[end].0] {
            let new = self.word[at..].to_string();
            self.replace(i, end, &new, why);
        } else if can_be_khanda_ta && (joiner.is_some() || !joins_ta(next)) {
            self.doubts.push(Doubt { at, start, len, to: "ৎ", why: Why::KhandaTa });
        } else if self.marks.iter().map(|m| m.1).eq(['া', 'ে']) {
            // ো typed in the wrong order.
            let offset = self.chars[marks_from].0 - start;
            let (at, start) = (at + offset, start + offset);
            self.doubts.push(Doubt { at, start, len: "াে".len(), to: "ো", why: Why::Sign });
        }
        end
    }

    /// Collect the marks of the letter `first` in `self.marks`, without what is
    /// doubled or split in two. Returns the letter, which may be another one
    /// with its marks, a joiner after the marks, and what was wrong.
    fn read_marks(&mut self, first: char, from: usize, end: usize) -> (char, Option<char>, Why) {
        let mut letter = first;
        let mut joiner = None;
        let mut why = Why::Invisible;
        let marks = &mut self.marks;
        marks.clear();
        for &(_, c) in &self.chars[from..end] {
            match (marks.last().map(|m| m.1), c) {
                // Without anything here the letters would join. ZWNJ is how to
                // say that they should not.
                (Some(HASANTA), c) if is_junk(c) => joiner = joiner.or(Some(ZWNJ)),
                (_, c) if is_junk(c) => {}
                (_, c) if is_joiner(c) => joiner = joiner.or(Some(c)),
                // Further away it says nothing about a ব, which is then right as
                // often as not.
                (last, NUKTA) if with_nukta(first).is_some() && (first != 'ব' || last.is_none()) => {
                    letter = with_nukta(first).unwrap();
                    if last.is_some() {
                        why = Why::Sign;
                    } else if why == Why::Invisible {
                        why = Why::Letter;
                    }
                }
                (None, 'া') if first == 'অ' => {
                    letter = 'আ';
                    why = Why::Sign;
                }
                (Some('ে'), 'া' | '\u{09D7}') => {
                    let (before, _) = marks.pop().unwrap();
                    let whole = if c == 'া' { 'ো' } else { 'ৌ' };
                    joiner = None;
                    if marks.last().is_some_and(|m| m.1 == whole) {
                        why = Why::Sign;
                    } else {
                        marks.push((before, whole));
                        if why == Why::Invisible {
                            why = Why::Letter;
                        }
                    }
                }
                // Hasanta + joiner + hasanta could mean several things.
                (Some(HASANTA), HASANTA) if joiner.is_none() => why = Why::Sign,
                _ => marks.push((joiner.take(), c)),
            }
        }
        // Two are a slip of the finger; more are drawn out on purpose: নাাাা.
        let mut k = 0;
        while k < marks.len() {
            let same = marks[k..].iter().take_while(|m| m.1 == marks[k].1).count();
            if same == 2 && marks[k].1 != HASANTA {
                marks.remove(k + 1);
                why = Why::Sign;
                k += 1;
            } else {
                k += same;
            }
        }
        (letter, joiner, why)
    }

    /// Add the marks to the word, with the joiners that do something. They
    /// matter around a hasanta that joins letters, and before the vowel signs
    /// that form ligatures.
    fn write_marks(&mut self, letter: char, was_ba: bool, joiner: Option<char>, next: char, ya: bool) {
        let ends_in_hasanta = self.marks.last().is_some_and(|m| m.1 == HASANTA);
        // Only র also joins a vowel, as in নৈর্ঋত.
        let joins = ends_in_hasanta && (is_consonant(next) || letter == 'র' && is_letter(next));
        for (k, &(before, mark)) in self.marks.iter().enumerate() {
            let on_letter = k == 0 || k == 1 && self.marks[0].1 == NUKTA;
            let joining = joins && on_letter && k == self.marks.len() - 1;
            let before = match mark {
                // ্য after a visible র, as in র‍্যাব, needs a ZWJ. With no joiner
                // this is a reph, but ব় cannot have been meant to be one.
                HASANTA if joining && ya && joiner.is_none() => {
                    (matches!(letter, 'র' | '\u{09F0}') && (before.is_some() || was_ba)).then_some(ZWJ)
                }
                HASANTA if joining || k > 0 && self.marks[k - 1].1 == HASANTA => before,
                'ী' | 'ু' | 'ূ' | 'ৃ' | 'ৌ' if on_letter => before,
                _ => None,
            };
            self.word.extend(before);
            self.word.push(mark);
        }
        // A half form at the end of a word can only be meant.
        let half = ends_in_hasanta && joiner == Some(ZWJ);
        self.word.extend(joiner.filter(|_| joins || half || is_foreign(next)));
    }

    /// Turn the characters from `i` to `end` into `new`, leaving alone what
    /// they have in common at both ends.
    fn replace(&mut self, i: usize, end: usize, new: &str, why: Why) {
        let (start, end) = (self.chars[i].0, self.chars[end].0);
        let old = &self.text[start..end];
        let same = |(a, b): &(char, char)| a == b;
        let head: usize = old.chars().zip(new.chars()).take_while(same).map(|(c, _)| c.len_utf8()).sum();
        let (old, new) = (&old[head..], &new[head..]);
        let tail: usize = old.chars().rev().zip(new.chars().rev()).take_while(same).map(|(c, _)| c.len_utf8()).sum();
        let to = new[..new.len() - tail].to_string();
        if !(old.is_empty() && new.is_empty()) {
            self.edits.push(Edit { start: start + head, end: end - tail, to, why, sure: true });
        }
    }

    /// Report the doubts that are right to have: without them this is a known
    /// word. That it is known as it is says little, because উত্সব and the like
    /// are so common that they are in the lexicon.
    fn settle_doubts(&mut self) {
        let known_with = |doubts: &[&Doubt]| {
            let mut word = self.word.clone();
            for d in doubts.iter().rev() {
                word.replace_range(d.at..d.at + d.len, d.to);
            }
            (self.known)(&word)
        };
        // Both in তত্ক্ষণাত্, or else one of them.
        let all: Vec<&Doubt> = self.doubts.iter().collect();
        let wrong = if all.is_empty() || known_with(&all) {
            all
        } else {
            all.into_iter().find(|d| known_with(&[d])).into_iter().collect()
        };
        for d in wrong {
            let (start, end) = (d.start, d.start + d.len);
            self.edits.push(Edit { start, end, to: d.to.into(), why: d.why, sure: false });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Why::*;

    /// Like the real lexicon, it has some wrong words.
    const WORDS: &[&str] = &[
        "উৎসব",
        "উত্সব",
        "উৎপত্তি",
        "তৎক্ষণাৎ",
        "হঠাৎ",
        "ভর্ৎসনা",
        "ভবিষ্যৎবাণী",
        "যত্ন",
        "যৎন",
        "দুঃখ",
        "নিঃশেষ",
        "তোমার",
        "পুরোনো",
        "বিড়াল",
        "র‍্যাব",
    ];

    fn known(word: &str) -> bool {
        WORDS.contains(&crate::units::normalize(word).as_str()) || word == "র‍্যাব"
    }

    fn apply<'a>(text: &str, edits: impl Iterator<Item = &'a Edit>) -> String {
        let (mut out, mut at) = (String::new(), 0);
        for e in edits {
            assert!(at <= e.start && e.start < e.end, "{e:?} in {text}");
            out += &text[at..e.start];
            out += &e.to;
            at = e.end;
        }
        out + &text[at..]
    }

    /// The text after the sure edits, and after all of them.
    fn fix(text: &str) -> (String, String) {
        let edits = find(text, &known);
        let (sure, all) = (apply(text, edits.iter().filter(|e| e.sure)), apply(text, edits.iter()));
        for t in [&sure, &all] {
            assert!(find(t, &known).iter().all(|e| !e.sure), "{text:?} gives {t:?}, which has flaws");
        }
        (sure, all)
    }

    #[track_caller]
    fn sure(text: &str, want: &str, why: Why) {
        assert_eq!(fix(text).0, want);
        assert!(find(text, &known).iter().all(|e| e.sure && e.why == why), "{:?}", find(text, &known));
    }

    #[track_caller]
    fn asks(text: &str, want: &str, why: Why) {
        assert_eq!(fix(text), (text.to_string(), want.to_string()));
        assert!(find(text, &known).iter().all(|e| !e.sure && e.why == why));
    }

    #[track_caller]
    fn fine(text: &str) {
        assert_eq!(find(text, &known), []);
    }

    #[test]
    fn letters_in_two_parts() {
        sure("সময\u{9BC} বড\u{9BC} গাঢ\u{9BC}", "সম\u{9DF} ব\u{9DC} গা\u{9DD}", Letter);
        sure("আমাদেব\u{9BC}", "আমাদের", Letter);
        sure("গড\u{9BC}\u{9BC}ে", "গ\u{9DC}ে", Letter);
        sure("ক\u{9C7}\u{9BE}ন ম\u{9C7}\u{9D7}", "ক\u{9CB}ন ম\u{9CC}", Letter);
        // One edit, and just for the letter.
        let edits = find("হয\u{9BC}ে", &known);
        assert_eq!(edits, [Edit { start: 3, end: 9, to: "\u{9DF}".into(), why: Letter, sure: true }]);
        // Not a রি.
        fine("বি\u{9BC}জ্ঞাপন");
        // Written on purpose, for the z in names.
        fine("জ\u{9BC}ুকারবার্গ জু\u{9BC}");
    }

    #[test]
    fn signs() {
        sure("বডা\u{9BC}", "ব\u{9DC}া", Sign);
        sure("বড্\u{9BC}", "ব\u{9DC}্", Sign);
        sure("অ\u{9BE}মি অ\u{9BE}\u{981}শ", "আমি আঁশ", Sign);
        sure("সাাথে তাঁঁর মৃৃত্যু সমূূহ", "সাথে তাঁর মৃত্যু সমূহ", Sign);
        sure("ফেব্্রুয়ারি", "ফেব্রুয়ারি", Sign);
        sure("ক\u{9C7}\u{9BE}\u{9C7}\u{9BE}ন", "কোন", Sign);
        // Vowels that are drawn out, and an অ্যা.
        fine("নাআআ ওওও নাাাা কীীীী অ্যাপ");
        asks("তা\u{9C7}মার পুরা\u{9C7}না\u{9C7}", "তোমার পুরোনো", Sign);
        fine("সমস্যা\u{9C7}র");
    }

    #[test]
    fn invisible() {
        sure("\u{FEFF}আমি \u{200B}তু\u{AD}মি১\u{200B} যাই\u{200C}, বই\u{200D}", "আমি তুমি১ যাই, বই", Invisible);
        sure("রেখেছে\u{200C}\u{200D}” ওহ্\u{200C} না", "রেখেছে” ওহ্ না", Invisible);
        sure("সালাহ্\u{200C}উদ্দিন", "সালাহ্উদ্দিন", Invisible);
        // The letters did not join before either.
        sure("উদ্\u{200B}ঘাটন", "উদ্\u{200C}ঘাটন", Invisible);
        // Not next to anything Bangla.
        fine("\u{FEFF}Hello \u{200B} ।\u{200B}");
    }

    #[test]
    fn ya_phala_of_ra() {
        sure("র\u{200C}্যাব ৱ র\u{200C}\u{200C}্যাব", "র\u{200D}্যাব ৱ র\u{200D}্যাব", Invisible);
        sure("ব\u{9BC}্যাব", "র\u{200D}্যাব", Letter);
        sure("ব\u{200C}্যাংক স\u{200D}্যার", "ব্যাংক স্যার", Invisible);
        fine("র\u{200D}্যাব কার্য");
        // Not a ya-phala.
        fine("র\u{200C}্\u{9DF}");
        assert_eq!(fix("র\u{200C}্য\u{9BC}").0, "র\u{200C}্\u{9DF}");
        assert_eq!(fix("র\u{200C}্যা\u{9BC}").0, "র\u{200C}্\u{9DF}া");
    }

    #[test]
    fn joiners_that_matter() {
        fine("উদ্\u{200C}ঘাটন ক্\u{200D}ষ ঠিক\u{200D}্রে র্\u{200C}ই");
        fine("র\u{200D}ূপ শ\u{200C}ু গ\u{200D}ু ক্\u{200D} হলো");
        fine("👨\u{200D}👩\u{200D}👧 ❤\u{FE0F}\u{200D}🔥 می\u{200C}خواهم क्\u{200D}ष ক\u{200D}ه");
    }

    #[test]
    fn khanda_ta() {
        sure("উত্\u{200D}সব ভবিষ্যত্\u{200D}", "উৎসব ভবিষ্যৎ", KhandaTa);
        // Even though the lexicon has this too.
        asks("উত্সব", "উৎসব", KhandaTa);
        asks("উত্\u{200C}সব হঠাত্, ভর্ত্সনা।", "উৎসব হঠাৎ, ভর্ৎসনা।", KhandaTa);
        asks("ভবিষ্যত্\u{200C}বাণী", "ভবিষ্যৎবাণী", KhandaTa);
        asks("তত্ক্ষণাত্ উত্পত্তি", "তৎক্ষণাৎ উৎপত্তি", KhandaTa);
        // A conjunct, and a word it cannot tell about.
        fine("যত্ন উত্ফলক ন্ত্\u{200D}");
    }

    #[test]
    fn visarga() {
        asks("দু:খ, নি:শেষ", "দুঃখ, নিঃশেষ", Visarga);
        fine("নাম:করিম দু: খ দু:: খ ১০:৩০ দু:১ http://খ");
        // Two flaws in one word.
        assert_eq!(fix("দু\u{200B}:\u{FEFF}খ").1, "দুঃখ");
    }

    #[test]
    fn danda() {
        asks("আমি যাই|", "আমি যাই।", Danda);
        asks("আমি যাই |\r\nতুমি যাও| সে আসে", "আমি যাই ।\r\nতুমি যাও। সে আসে", Danda);
        asks("আমি যাই\u{9F7} সে আসে \u{9F7}", "আমি যাই। সে আসে ।", Danda);
        fine("১২\u{9F7} \u{9F7}");
        fine("খবর | প্রথম আলো");
        fine("|নাম|বয়স|\n| ক | খ |\nক|খ\nx|\n১|\n|");
    }

    /// Every short text made of the characters that have rules.
    #[test]
    fn nothing_is_left_or_overlaps() {
        let parts: Vec<char> = "অতরবযক\u{9BE}\u{9C7}\u{9C1}\u{9BC}\u{9CD}\u{200C}\u{200D}\u{200B}: ".chars().collect();
        for n in 0..parts.len().pow(4) {
            let text: String = (0..4).map(|k| parts[n / parts.len().pow(k) % parts.len()]).collect();
            // Anything may be a word.
            for known in [&|_: &str| true, &|_: &str| false] as [&dyn Fn(&str) -> bool; 2] {
                let edits = find(&text, known);
                if edits.is_empty() {
                    continue;
                }
                for sure_only in [true, false] {
                    let fixed = apply(&text, edits.iter().filter(|e| e.sure || !sure_only));
                    assert!(find(&fixed, known).iter().all(|e| !e.sure), "{text:?} gives {fixed:?}");
                }
            }
        }
    }
}
