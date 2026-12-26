//! Text for Bijoy fonts such as SutonnyMJ, to and from Unicode.
//!
//! Such text is ordinary Windows-1252 characters that the font draws as Bangla,
//! in the order they are seen: ি comes before its consonants and reph after.
//!
//! The tables were read off glyphs, not taken from another converter. The codes
//! of older fonts come from drawing every code of two free fonts, Kalpurush ANSI
//! and Siyam Rupali ANSI; those of newer fonts from the SutonnyMJ embedded in
//! some 70 PDFs of the Bangladesh Gazette (2013 to 2025). Which of several
//! shapes a letter gets, such as y or z for ু, follows what those gazettes do.
//!
//! Newer fonts draw Í æ ø ÿ Ð — as other letters than older ones do. Both kinds
//! of text are read at once: the neighbours of a code tell what it means.

use std::collections::HashMap;
use std::sync::OnceLock;

/// Which fonts the output is for: they draw some characters differently.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fonts {
    Newer,
    Older,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Converted {
    pub text: String,
    /// Characters with no counterpart, each once, in order of appearance, and no
    /// more than anyone would read. They are in `text` unchanged.
    pub unknown: Vec<char>,
}

/// Text in another script altogether has thousands.
pub const MOST_UNKNOWN: usize = 200;

impl Converted {
    fn keep(&mut self, c: char, known: bool) {
        self.text.push(c);
        if !known && self.unknown.len() < MOST_UNKNOWN && !self.unknown.contains(&c) {
            self.unknown.push(c);
        }
    }
}

/// A code, then what it draws. The first part of a conjunct ends in a hasanta,
/// and a part that hangs on a letter begins with one. `meaning` has the codes
/// that depend on their neighbours.
const CODES: &str = "
    Aঅ Bই Cঈ Dউ Eঊ Fঋ Gএ Hঐ Iও Jঔ
    Kক Lখ Mগ Nঘ Oঙ Pচ Qছ Rজ Sঝ Tঞ Uট Vঠ Wড Xঢ Yণ Zত _থ `দ aধ bন cপ dফ eব fভ gম hয iর jল kশ lষ mস nহ
    o\u{09DC} p\u{09DD} q\u{09DF} rৎ sং tঃ uঁ
    vা wি xী yু zু ~ূ ‚ূ ƒূ „ৃ …ৃ †ে ‡ে ˆৈ ‰ৈ Š\u{09D7}
    0০ 1১ 2২ 3৩ 4৪ 5৫ 6৬ 7৭ 8৮ 9৯ |। \\॥ $৳ Ñ— Ò“ Ó” Ô‘ Õ’
    &্ ©র্ •ঙ্ ”চ্ ˜দ্ ™দ্ šন্ ›ন্ ¤ম্ ®ষ্ ¯স্
    ‹্ক Œ্ক্র ‘্তু ’্থ —্ত ¿্ত্র œ্ন è্ন ú্প ^্ব ¡্ব ¦্ব Ÿ্ব ¢্ভ £্ভ্র ¥্ম §্ম ¨্য ª্র «্র Ö্র ¬্ল
    °ক্ক ±ক্ট ³ক্ত ´ক্ম µক্র ¶ক্ষ ²ক্ষ্ম ·ক্স ¸গু ¹গ্গ ºগ্দ »গ্ধ ¼ঙ্ক ½ঙ্গ
    ¾জ্জ Àজ্ঝ Áজ্ঞ Âঞ্চ Ãঞ্ছ Äঞ্জ Åঞ্ঝ Æট্ট Çড্ড Èণ্ট Éণ্ঠ Êণ্ড
    Ëত্ত Ìত্থ Îত্র Ïদ্দ ×দ্ধ Øদ্ব Ùদ্ম Úন্ঠ Ûন্ড Üন্ধ Ýন্স Þপ্ট ßপ্ত àপ্প áপ্স
    âব্জ ãব্দ äব্ধ åভ্র çম্ফ éল্ক êল্গ ëল্ট ìল্ড íল্প îল্ফ
    ïশু ðশ্চ ñশ্ছ òষ্ণ óষ্ট ôষ্ঠ õষ্ফ öস্খ ÷স্ট ùস্ফ ûহু üহৃ ýহ্ন þহ্ম";

/// Conjuncts written with more than one code, or with another in older fonts
/// (the third part). Conjuncts that are one code in both are found in `CODES`,
/// and what is nowhere is put together from the parts.
const SPELT: &str = "
    র\u{200D}=i আ=Av ক্ষ=ÿ=¶ ক্ষ্ণ=ÿè=¶è ঙ্খ=•L ঙ্ঘ=•N ঙ্ম=•g ঙ্ক্ষ=•ÿ=•¶ চ্চ=”P চ্ছ=”Q চ্ঞ=”T
    ণ্ড=Ð=Ê ণ্ণ=Yè ণ্ন=Yœ ত্ম=Z¥ দ্গ=˜M দ্ঘ=˜N দ্ভ=™¢ দ্ভ্র=™£
    ন্ত=šÍ=š— ন্ত্র=š¿ ন্থ=š’ ন্ব=š^ ম্ন=gœ ম্প=¤ú ম্ব=¤^ ম্ভ=¤¢ ম্ভ্র=¤£ ম্ম=¤§
    ষ্ক=®‹ ষ্ক্র=®Œ ষ্প=®ú ষ্ম=®§ স্ক=¯‹ স্ক্র=¯Œ স্ত=¯Í=¯— স্ত্র=¯¿ স্থ=¯’ স্ন=mœ স্প=¯ú
    স্ব=¯^ স্ম=¯§ হ্ণ=nè";

/// Windows-1252 at 0x80 to 0x9F, for text that was read as Latin-1.
const CP1252: &str = "€\u{81}‚ƒ„…†‡ˆ‰Š‹Œ\u{8D}Ž\u{8F}\u{90}‘’“”•–—˜™š›œ\u{9D}žŸ";

/// Codes that end in র, whose ু and ূ have a shape of their own.
const RAS: &str = "iª«ÖµÎ¿Œ£å";

/// Letters below which newer text has ্ল as ø. After others it is ¬, as in older
/// text, because there ø is স্ন.
const OVER_LA: &str = "KMRUWZ_`cdefgjkmn¤¯®ú‹";

const HASANTA: char = '্';
const ZWNJ: char = '\u{200C}';
const ZWJ: char = '\u{200D}';

fn codes() -> &'static HashMap<char, &'static str> {
    static CELL: OnceLock<HashMap<char, &str>> = OnceLock::new();
    CELL.get_or_init(|| {
        let split = |t: &'static str| t.chars().next().map(|c| (c, &t[c.len_utf8()..]));
        CODES.split_whitespace().filter_map(split).collect()
    })
}

/// Letters and conjuncts to codes, for newer and older fonts.
fn spelt() -> &'static HashMap<&'static str, [String; 2]> {
    static CELL: OnceLock<HashMap<&str, [String; 2]>> = OnceLock::new();
    CELL.get_or_init(|| {
        let whole = |t: &str| t.starts_with(is_letter) && !t.ends_with(['ু', 'ৃ', HASANTA]);
        let single = codes().iter().filter(|(_, t)| whole(t)).map(|(c, t)| (*t, [c.to_string(), c.to_string()]));
        let more = SPELT.split_whitespace().filter_map(|entry| {
            let mut parts = entry.split('=');
            let (text, newer) = (parts.next()?, parts.next()?);
            Some((text, [newer.to_string(), parts.next().unwrap_or(newer).to_string()]))
        });
        single.chain(more).collect()
    })
}

fn is_consonant(c: char) -> bool {
    matches!(c, 'ক'..='ন' | 'প'..='র' | 'ল' | 'শ'..='হ' | '\u{09DC}' | '\u{09DD}' | '\u{09DF}')
}

fn is_letter(c: char) -> bool {
    is_consonant(c) || matches!(c, 'অ'..='ঋ' | 'এ' | 'ঐ' | 'ও' | 'ঔ' | 'ৎ')
}

fn is_sign(c: char) -> bool {
    matches!(c, 'া'..='ৃ' | 'ে' | 'ৈ' | 'ো' | 'ৌ' | '\u{09D7}')
}

/// Whether a code is a letter or a part of one, not a digit or punctuation.
fn is_part(c: char) -> bool {
    let bangla = |t: &&str| t.starts_with(|c: char| ('\u{0981}'..='\u{09DF}').contains(&c));
    "ÍæøÿÐ“–".contains(c) || codes().get(&c).is_some_and(bangla)
}

/// What the code at `i` draws among its neighbours; `None` if it is not Bangla
/// there. Punctuation shares codes with parts that need a letter to hang on.
fn meaning(word: &[char], i: usize) -> Option<&'static str> {
    let c = word[i];
    let before = i.checked_sub(1).map(|k| word[k]);
    let next = word.get(i + 1).copied();
    let follows = |set: &str| before.is_some_and(|b| set.contains(b));
    // A reph may be written before the vowel sign or after it.
    let base = if before == Some('©') { i.checked_sub(2).map(|k| word[k]) } else { before };
    let on = |set: &str| base.is_some_and(|b| set.contains(b));
    let ra = on(RAS) || on("ø¬");
    let attached = before.is_some_and(is_part);
    let leads = next.is_some_and(is_part);
    let usual = codes().get(&c).copied();
    match c {
        'Í' if follows("š¯¤®") => Some("্ত"),
        'Í' => Some("ত্ম"),
        'æ' if ra => Some("ু"),
        'æ' => Some("ম্ন"),
        // ্ল hangs on a consonant, and স্ন begins a word or comes after a vowel.
        'ø' if follows(OVER_LA) => Some("্ল"),
        'ø' => Some("স্ন"),
        // Some converters write ্ল as a soft hyphen or a minus sign.
        '\u{AD}' | '\u{2212}' => (follows(OVER_LA) && leads).then_some("্ল"),
        'ÿ' if follows("L") && !(i > 1 && is_part(word[i - 2])) => Some("\u{09DC}্গ"),
        'ÿ' => Some("ক্ষ"),
        'Ð' => Some(if attached { "ণ্ড" } else { "-" }),
        '“' => ra.then_some("ু"),
        '–' => on("op").then_some("ু"),
        // In পঙ্ক্তি too, but not in "অঙ্ক—".
        '—' if follows("¼") => usual.filter(|_| i > 1 && "w†‡".contains(word[i - 2])),
        '—' => usual.filter(|_| follows("š¯¤®")),
        '‘' | '’' => usual.filter(|_| follows("š¯")),
        '”' => usual.filter(|_| next.is_some_and(|n| "PQTh".contains(n))),
        '…' => usual.filter(|_| follows("KZ³‹×Í—©") || attached && leads && !follows("i")),
        '°' | '‰' => usual.filter(|_| !before.is_some_and(|b| b.is_ascii_digit())),
        '×' | '÷' => usual.filter(|_| attached || leads),
        '™' if next.is_some_and(|n| "¢£".contains(n)) => usual,
        '®' => usual.filter(|_| leads),
        '™' => usual.filter(|_| attached && leads),
        '•' => usual.filter(|_| attached),
        // Below other letters it is the ন of হ্ন.
        'è' if follows("Ynÿ¶") => Some("্ণ"),
        _ => usual,
    }
}

/// One letter or conjunct with its signs, while it is being read.
#[derive(Default)]
struct Cluster {
    /// ি ে ৈ, which come first.
    lead: &'static str,
    reph: bool,
    letters: String,
    signs: String,
    /// How many ঁ: a slip of the finger is kept.
    chandrabindu: usize,
}

#[derive(Default)]
struct Reader {
    out: Converted,
    now: Cluster,
    /// The letters before a hasanta that shows, if that is what was just read.
    broken: Option<String>,
}

impl Reader {
    fn finish(&mut self) {
        let Cluster { lead, reph, mut letters, mut signs, chandrabindu } = std::mem::take(&mut self.now);
        let out = &mut self.out.text;
        let mut reph_at = None;
        if let Some(last) = self.broken.take_if(|_| !letters.is_empty()) {
            // A reph over the end of র্ত্স belongs at its start.
            reph_at = out.strip_suffix(HASANTA).and_then(|o| o.strip_suffix(&last)).map(str::len);
            // K&K is ক্‌ক: the writer chose the visible hasanta over °.
            if !reph && would_join(&last, &letters) {
                out.push(ZWNJ);
            }
        }
        if letters == "অ" && signs.starts_with('া') {
            letters = "আ".into();
            signs.drain(..'া'.len_utf8());
        }
        if reph {
            out.insert_str(reph_at.unwrap_or(out.len()), "র্");
        }
        out.push_str(&letters);
        let joined = match (lead, signs.chars().next()) {
            ("ে", Some('া')) => Some("ো"),
            ("ে", Some('\u{09D7}')) => Some("ৌ"),
            _ => None,
        };
        out.push_str(joined.unwrap_or(lead));
        out.push_str(&signs[if joined.is_some() { 'া'.len_utf8() } else { 0 }..]);
        out.push_str(&"ঁ".repeat(chandrabindu));
    }

    fn other(&mut self, text: &str) {
        self.finish();
        self.broken = None;
        self.out.text.push_str(text);
    }

    fn raw(&mut self, c: char) {
        const COMMON: &str = "‘’“”–—…•©®™°×÷«»§¶£¢¥¦¬‰\u{A0}\u{AD}−‐‑।॥৳\u{200B}\u{200C}\u{200D}\u{FEFF}";
        self.other("");
        self.out.keep(c, c.is_ascii() || COMMON.contains(c));
    }

    fn word(&mut self, word: &[char]) {
        for (i, &c) in word.iter().enumerate() {
            match meaning(word, i) {
                Some("্") if self.can_break() => {
                    let next = (i + 1 < word.len()).then(|| meaning(word, i + 1)).flatten();
                    self.hasanta(next.is_some_and(|n| n.starts_with(is_letter)));
                }
                Some(text) => self.part(c, text),
                None => self.raw(c),
            }
        }
        self.other("");
    }

    fn can_break(&self) -> bool {
        !self.now.letters.is_empty() && !self.now.letters.ends_with(HASANTA)
    }

    /// A hasanta that shows. A ে typed before both letters belongs to the second.
    fn hasanta(&mut self, letter_follows: bool) {
        let letters = self.now.letters.clone();
        let lead = if letter_follows { std::mem::take(&mut self.now.lead) } else { "" };
        self.other("্");
        self.broken = Some(letters);
        self.now.lead = lead;
    }

    fn part(&mut self, c: char, text: &'static str) {
        let now = &mut self.now;
        let open = now.letters.ends_with(HASANTA);
        match text {
            "ি" | "ে" | "ৈ" => {
                self.finish();
                self.now.lead = text;
            }
            "ঁ" if !now.letters.is_empty() => now.chandrabindu += 1,
            "র্" if !now.letters.is_empty() && !now.reph => now.reph = true,
            _ if text.starts_with(HASANTA) => {
                // g&œ is ম্ন typed the long way round.
                let after_break = now.letters.is_empty() && self.broken.take().is_some();
                if text == "্" || (now.letters.is_empty() && !after_break) {
                    return self.raw(c);
                }
                if now.letters == "অ" && now.signs == "া" {
                    (now.letters, now.signs) = ("আ".into(), String::new());
                }
                if now.letters == "র" && text == "্য" {
                    now.letters.push(ZWJ);
                }
                let tail = if open || after_break { &text[HASANTA.len_utf8()..] } else { text };
                self.letters(tail);
            }
            "র্" => self.raw(c),
            _ if text.starts_with(is_letter) => {
                if !open && !now.letters.is_empty() {
                    self.finish();
                }
                self.letters(text);
            }
            _ if text.starts_with(is_sign) && !(now.letters.is_empty() && now.lead.is_empty()) => {
                now.signs.push_str(text)
            }
            _ => self.other(text),
        }
    }

    /// Add to the letters. Some codes have a vowel sign drawn in (¸ is গু).
    fn letters(&mut self, text: &str) {
        let letters = text.trim_end_matches(is_sign);
        self.now.letters.push_str(letters);
        self.now.signs.push_str(&text[letters.len()..]);
    }
}

/// Whether a plain hasanta between these would not show.
fn would_join(last: &str, letters: &str) -> bool {
    let shows = || spell(&format!("{last}্{letters}"), Fonts::Newer).starts_with(&(spell(last, Fonts::Newer) + "&"));
    letters.starts_with(is_consonant) && (last == "র" || !shows())
}

/// Bijoy to Unicode. Reads both generations of fonts, and leaves text that is
/// Unicode Bangla already as it is.
pub fn to_unicode(bijoy: &str) -> Converted {
    let mut reader = Reader::default();
    let bijoy: Vec<char> = bijoy.chars().map(from_latin1).collect();
    for run in bijoy.split_inclusive(|c| c.is_whitespace()) {
        let (word, space) = match run.split_last() {
            Some((c, word)) if c.is_whitespace() => (word, Some(c)),
            _ => (run, None),
        };
        // A taka sign from elsewhere may stand before Bijoy digits.
        if word.iter().any(|&c| c != '৳' && ('\u{0980}'..='\u{09FF}').contains(&c)) {
            reader.out.text.extend(word);
        } else {
            reader.word(word);
        }
        reader.out.text.extend(space);
    }
    reader.out
}

fn from_latin1(c: char) -> char {
    match c {
        '\u{80}'..='\u{9F}' => CP1252.chars().nth(c as usize - 0x80).unwrap_or(c),
        _ => c,
    }
}

/// The spelling of letters with a hasanta between them, `&` where they cannot
/// be joined. As few of those as possible, then as few codes as possible.
fn spell(text: &str, fonts: Fonts) -> String {
    #[derive(Clone, Copy)]
    struct Step<'a> {
        cost: (usize, usize),
        code: &'a str,
        next: usize,
        /// Whether the next letter hangs on this one instead of standing whole.
        hangs: bool,
    }
    let starts: Vec<usize> = std::iter::once(0).chain(text.match_indices(HASANTA).map(|(i, h)| i + h.len())).collect();
    let n = starts.len();
    let upto = |i: usize| if i < n { starts[i] - HASANTA.len_utf8() } else { text.len() };
    let table = spelt();
    // Worked out from the end: the best way on from each letter, standing whole
    // and hanging on the one before.
    let end = Step { cost: (0, 0), code: "", next: n, hangs: true };
    let mut best = vec![[end; 2]; n + 1];
    for i in (0..n).rev() {
        let mut whole: Option<Step> = None;
        let mut offer = |s: Step<'static>| {
            if whole.is_none_or(|w| s.cost < w.cost) {
                whole = Some(s);
            }
        };
        for next in (i + 1..=n.min(i + 3)).rev() {
            if let Some(found) = table.get(&text[starts[i]..upto(next)]) {
                let code = found[fonts as usize].as_str();
                let (breaks, len) = best[next][1].cost;
                let cost = (breaks + code.matches('&').count(), len + code.chars().count());
                offer(Step { cost, code, next, hangs: true });
            }
        }
        let first = text[starts[i]..].chars().next();
        if let Some(code) = first.and_then(first_part).filter(|_| i + 1 < n) {
            let (breaks, len) = best[i + 1][0].cost;
            offer(Step { cost: (breaks, len + 1), code, next: i + 1, hangs: false });
        }
        let whole = whole.unwrap_or(Step { cost: (n, n), code: "", next: i + 1, hangs: true });
        let mut hung = Step { cost: (whole.cost.0 + 1, whole.cost.1 + 1), code: "&", next: i, hangs: false };
        if upto(i + 1) - starts[i] == 3 && matches!(first, Some('য' | 'র' | 'ব' | 'ম' | 'ন' | 'ল')) {
            let (breaks, len) = best[i + 1][1].cost;
            if (breaks, len + 1) < hung.cost {
                hung = Step { cost: (breaks, len + 1), code: "", next: i + 1, hangs: true };
            }
        }
        best[i] = [whole, hung];
    }
    let mut out = String::new();
    let (mut i, mut hangs) = (0, false);
    while i < n {
        let step = best[i][hangs as usize];
        match text[starts[i]..].chars().next() {
            Some(c) if step.code.is_empty() => out.push(hanging(c, out.chars().last(), fonts)),
            _ => out.push_str(step.code),
        }
        (i, hangs) = (step.next, step.hangs);
    }
    out
}

/// The shape of a letter that is the first part of some conjunct not in `SPELT`.
fn first_part(c: char) -> Option<&'static str> {
    Some(match c {
        'ন' => "›",
        'ম' => "¤",
        'স' => "¯",
        'ষ' => "®",
        'ঙ' => "•",
        _ => return None,
    })
}

/// The shape of a second letter below or beside the code before it.
fn hanging(c: char, on: Option<char>, fonts: Fonts) -> char {
    let on = |set: &str| on.is_some_and(|b| set.contains(b));
    match c {
        'য' => '¨',
        'র' if on("cMkSV") => 'Ö',
        'র' if on("dnR") => '«',
        'র' => 'ª',
        'ব' if on("aen") => 'Ÿ',
        'ব' if on("kjÏ") => '¦',
        'ব' => '¡',
        'ম' => '¥',
        'ন' => 'œ',
        _ if fonts == Fonts::Newer && on(OVER_LA) && !on("Kd") => 'ø',
        _ => '¬',
    }
}

/// A vowel sign after the code it is joined to.
fn sign(c: char, on: Option<char>, fonts: Fonts) -> char {
    let on = |set: &str| on.is_some_and(|b| set.contains(b));
    // The wide bowls of µ and Œ leave no room for the shape after র.
    let after_ra = on(RAS) && !on("µŒ");
    match c {
        'া' => 'v',
        'ী' => 'x',
        'ু' if after_ra => ['æ', '“'][fonts as usize],
        'ু' if on("op") => '–',
        'ু' if on("KZfQPSUWdÜôÿ¶×µŒ") => 'z',
        'ু' => 'y',
        'ূ' if after_ra => 'ƒ',
        'ূ' if on("KP") => '‚',
        'ূ' => '~',
        'ৃ' if on("KZ³‹×Í—") => '…',
        'ৃ' => '„',
        _ => 'Š',
    }
}

struct Writer {
    out: Converted,
    fonts: Fonts,
    /// Whether a Bangla letter was just written, so that a line on top goes on.
    joined: bool,
}

impl Writer {
    /// The signs that come before the letters: ি ে ৈ, and the first half of ো ৌ.
    fn lead(&mut self, c: char) {
        let code = match (c, self.joined) {
            ('ি', _) => 'w',
            ('ৈ', false) => 'ˆ',
            ('ৈ', true) => '‰',
            (_, false) => '†',
            (_, true) => '‡',
        };
        self.out.text.push(code);
        self.joined = true;
    }

    /// Letters joined by hasantas, with their signs. Returns how many characters
    /// that was.
    fn cluster(&mut self, text: &[char]) -> usize {
        let (letters, mut i) = read_letters(text);
        let mut signs = Vec::new();
        while let Some(&c) = text.get(i).filter(|&&c| is_sign(c) || c == 'ঁ' || is_joiner(c)) {
            signs.push(c);
            i += 1;
        }
        let (reph, letters) = match letters.strip_prefix("র্") {
            Some(rest) if !rest.is_empty() && !rest.starts_with(ZWNJ) => (true, rest),
            _ => (false, &letters[..]),
        };
        let mut codes: Vec<String> = Vec::new();
        for part in letters.split("্\u{200C}") {
            codes.extend(spell(part, self.fonts).split('&').map(String::from));
        }
        let reph = if reph { "©" } else { "" };
        // The signs belong to the last part, after any hasanta that shows.
        let last = codes.pop().unwrap_or_default();
        for (k, part) in codes.iter().enumerate() {
            self.out.text += &format!("{part}{}&", if k == 0 { reph } else { "" });
            self.joined = true;
        }
        let reph = if codes.is_empty() { reph } else { "" };
        for &c in signs.iter().filter(|c| matches!(c, 'ি' | 'ে' | 'ৈ' | 'ো' | 'ৌ')) {
            self.lead(c);
        }
        let below = signs.iter().find(|c| matches!(c, 'ু' | 'ৃ'));
        let drawn_in = match (last.as_str(), below) {
            _ if !reph.is_empty() => None,
            ("M", Some('ু')) => Some("¸"),
            ("k", Some('ু')) => Some("ï"),
            ("n", Some('ু')) => Some("û"),
            ("n", Some('ৃ')) => Some("ü"),
            ("šÍ" | "š—", Some('ু')) => Some("š‘"),
            ("¯Í" | "¯—", Some('ু')) => Some("¯‘"),
            _ => None,
        };
        self.out.text += drawn_in.unwrap_or(&last);
        // কর্তৃক is KZ…©K: here the reph goes after the sign.
        let mut reph = Some(reph);
        if !signs.contains(&'ৃ') {
            self.out.text += reph.take().unwrap_or("");
        }
        let mut chandrabindu = signs.iter().filter(|&&c| c == 'ঁ').count();
        let mut skip = below.filter(|_| drawn_in.is_some());
        for c in &signs {
            let c = match c {
                'ো' => 'া',
                'ৌ' => '\u{09D7}',
                _ if Some(c) == skip => {
                    skip = None;
                    continue;
                }
                _ => *c,
            };
            if is_sign(c) && !matches!(c, 'ি' | 'ে' | 'ৈ') {
                // Before a sign to the right, but after one below.
                if matches!(c, 'া' | 'ী' | '\u{09D7}') {
                    self.out.text += &"u".repeat(std::mem::take(&mut chandrabindu));
                }
                self.out.text.push(sign(c, last.chars().last(), self.fonts));
            }
        }
        self.out.text += reph.unwrap_or("");
        self.out.text += &"u".repeat(chandrabindu);
        self.joined = true;
        i
    }

    fn other(&mut self, c: char) {
        let codes = match c {
            '\u{09CD}' => "&",
            '\u{0964}' | '\u{09F7}' => "|",
            '\u{0965}' => "\\",
            '৳' => "$",
            // Curly quotes and dashes have the codes of Bangla letters, except here.
            '“' => "Ò",
            '”' => "Ó",
            '‘' => "Ô",
            '’' => "Õ",
            '–' | '—' | '―' | '‒' => "Ñ",
            '‐' | '‑' | '\u{2212}' => "-",
            '…' => "...",
            _ => "",
        };
        if !codes.is_empty() {
            self.out.text += codes;
        } else if let Some(digit) = (c as u32).checked_sub('০' as u32).and_then(|d| char::from_digit(d, 10)) {
            self.out.text.push(digit);
        } else {
            self.out.keep(c, (c.is_ascii() && !"$&@\\^_`|~".contains(c)) || c == '\u{A0}');
        }
        self.joined = c == HASANTA;
    }
}

fn is_joiner(c: char) -> bool {
    matches!(c, ZWNJ | ZWJ | '\u{200B}' | '\u{FEFF}')
}

/// The letters of one cluster in the composed form, and their length in the
/// text. A hasanta that must show keeps a ZWNJ, and র before a ya-phala a ZWJ.
fn read_letters(text: &[char]) -> (String, usize) {
    let mut out = String::new();
    let mut i = 0;
    loop {
        let mut letter = text[i];
        i += 1;
        if text.get(i) == Some(&'\u{09BC}') {
            let dotted = match letter {
                'ড' => '\u{09DC}',
                'ঢ' => '\u{09DD}',
                'য' => '\u{09DF}',
                'ব' => 'র',
                _ => letter,
            };
            i += (dotted != letter) as usize;
            letter = dotted;
        }
        out.push(letter);
        let joiners = |from: usize| text[from..].iter().take_while(|c| is_joiner(**c)).count();
        let hasanta = i + joiners(i);
        if text.get(hasanta) != Some(&HASANTA) {
            return (out, i);
        }
        let next = hasanta + 1 + joiners(hasanta + 1);
        let between = &text[hasanta + 1..next];
        match text.get(next) {
            Some(&c) if is_consonant(c) || c == 'ৎ' => {
                if out == "র" && c == 'য' && (hasanta > i || between.contains(&ZWJ)) {
                    out.push(ZWJ);
                }
                out.push(HASANTA);
                if between.contains(&ZWNJ) {
                    out.push(ZWNJ);
                }
                i = next;
            }
            // The old spelling of ৎ.
            _ if letter == 'ত' && between.contains(&ZWJ) => {
                out.pop();
                out.push('ৎ');
                return (out, next);
            }
            _ => return (out, i),
        }
    }
}

/// Whether there are letters, signs or digits of Unicode Bangla in it. The danda
/// and ৳ do not count: they are typed in Bijoy text too, and the danda in Hindi.
pub fn has_bangla(text: &str) -> bool {
    text.contains(|c| ('\u{0980}'..='\u{09F1}').contains(&c))
}

/// Unicode to Bijoy. Everything that is not Bangla stays as it is; what the
/// fonts would draw as something else is reported, except roman letters, which
/// are always given another font. Do not call it for a text without any Bangla
/// (`has_bangla`): that may be Bijoy already, where quotation marks and dashes
/// are parts of letters.
pub fn from_unicode(text: &str, fonts: Fonts) -> Converted {
    let text: Vec<char> = text.chars().collect();
    let mut writer = Writer { out: Converted::default(), fonts, joined: false };
    let mut i = 0;
    while i < text.len() {
        match text[i] {
            c if is_letter(c) => {
                i += writer.cluster(&text[i..]);
                continue;
            }
            'ং' | 'ঃ' | 'ঁ' => {
                writer.out.text.push(['u', 's', 't'][text[i] as usize - 'ঁ' as usize]);
                writer.joined = true;
            }
            c if is_sign(c) => {
                if !matches!(c, 'া' | 'ী'..='ৃ' | '\u{09D7}') {
                    writer.lead(c);
                }
                match c {
                    'ি' | 'ে' | 'ৈ' => {}
                    'ো' => writer.out.text.push('v'),
                    _ => writer.out.text.push(sign(c, None, fonts)),
                }
                writer.joined = true;
            }
            c if is_joiner(c) => {}
            c => writer.other(c),
        }
        i += 1;
    }
    writer.out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(bijoy: &str) -> String {
        to_unicode(bijoy).text
    }

    #[test]
    fn knows_text_without_bangla() {
        for text in ["cÖ¯‘Z K…wl wbe©vPb", "cÖ¯‘Z K…wl ৳500।", "“Hello” – it’s fine…", "नमस्ते।", "中文", ""]
        {
            assert!(!has_bangla(text), "{text}");
        }
        assert!(has_bangla("“ক”") && has_bangla("৫") && has_bangla("a া"));
        // A stretch of a longer text
        assert_eq!(from_unicode("“ – …", Fonts::Newer).text, "Ò Ñ ...");
    }

    /// Words as typed in the gazettes, each compared with its picture there.
    #[test]
    fn reads_newer_fonts() {
        for (bijoy, text) in [
            ("KZ…©cÿ", "কর্তৃপক্ষ"),
            ("KZ©„cÿ", "কর্তৃপক্ষ"),
            ("AvšÍR©vwZK", "আন্তর্জাতিক"),
            ("cÖ¯‘Z", "প্রস্তুত"),
            ("mswkøó", "সংশ্লিষ্ট"),
            ("DwjøwLZ", "উল্লিখিত"),
            ("A_©`‡Ð,", "অর্থদণ্ডে,"),
            ("m¤ú‡K©", "সম্পর্কে"),
            ("iæMœ", "রুগ্ন"),
            ("wbw®Œq", "নিষ্ক্রিয়"),
            ("†ZRw¯ŒqZv", "তেজস্ক্রিয়তা"),
            ("D™¢~Z", "উদ্ভূত"),
            ("DÌvwcZ", "উত্থাপিত"),
            ("j²xcyi", "লক্ষ্মীপুর"),
            ("ˆbwZK¯Ljb", "নৈতিকস্খলন"),
            ("öjb", "স্খলন"),
            ("msÿzä", "সংক্ষুব্ধ"),
            ("wPwýZ", "চিহ্নিত"),
            ("n«vmKiY", "হ্রাসকরণ"),
            ("AvnŸvb", "আহ্বান"),
            ("D”Pgvb", "উচ্চমান"),
            ("GjvKv, k„•Ljv", "এলাকা, শৃঙ্খলা"),
            ("†fŠ‡MvwjK", "ভৌগোলিক"),
            ("(cuvP)", "(পাঁচ)"),
            ("A¨vKv‡WwgK", "অ্যাকাডেমিক"),
            ("eo–qv", "বড়ুয়া"),
            ("Òe¨w³Ó 24/05/2018 wLªt|", "“ব্যক্তি” ২৪/০৫/২০১৮ খ্রিঃ।"),
        ] {
            assert_eq!(to_unicode(bijoy), Converted { text: text.into(), unknown: vec![] }, "{bijoy}");
        }
    }

    #[test]
    fn reads_older_fonts() {
        for (bijoy, text) in [
            ("cw¼— cv‡¼—q A¼— ", "পঙ্ক্তি পাঙ্ক্তে\u{09DF} অঙ্ক— "),
            ("welYœ ÿzYè", "বিষণ্ন ক্ষুণ্ণ"),
            ("cix¶v", "পরীক্ষা"),
            ("ch©š— mg¯—", "পর্যন্ত সমস্ত"),
            ("i“wP, iƒc", "রুচি, রূপ"),
            ("AvÍv", "আত্মা"),
            ("wbæ", "নিম্ন"),
            ("†øn", "স্নেহ"),
            ("fvÊvi", "ভাণ্ডার"),
            ("DÁ¡j K¬vm", "উজ্ঞ্বল ক্লাস"),
            ("Lÿ", "খড়্গ"),
            ("Zx¶è", "তীক্ষ্ণ"),
            ("Ac¯^v‡_© eû, ïay, ¸i“", "অপস্বার্থে বহু, শুধু, গুরু"),
        ] {
            assert_eq!(to_unicode(bijoy), Converted { text: text.into(), unknown: vec![] }, "{bijoy}");
        }
    }

    #[test]
    fn writes_both_fonts() {
        for (text, newer, older) in [
            ("আমার সোনার বাংলা", "Avgvi †mvbvi evsjv", "Avgvi †mvbvi evsjv"),
            ("কর্তৃপক্ষ", "KZ…©cÿ", "KZ…©c¶"),
            ("সমস্ত অন্তর", "mg¯Í AšÍi", "mg¯— Aš—i"),
            ("মন্ত্রী", "gš¿x", "gš¿x"),
            ("শুরু গুরু", "ïiæ ¸iæ", "ïi“ ¸i“"),
            ("উল্লেখ ক্লাস", "D‡jøL K¬vm", "D‡j¬L K¬vm"),
            ("দণ্ড", "`Ð", "`Ê"),
            ("স্নান নিম্ন আত্মা", "mœvb wbgœ AvZ¥v", "mœvb wbgœ AvZ¥v"),
            ("লক্ষ্মী তীক্ষ্ণ", "j²x Zxÿè", "j²x Zx¶è"),
            ("পৌঁছে চাঁদ কুঁড়ি", "†cuŠ‡Q Puv` Kzuwo", "†cuŠ‡Q Puv` Kzuwo"),
            ("র‍্যাব র্যাব", "i¨ve h©ve", "i¨ve h©ve"),
            ("সর্দিতে চট্টগ্রাম", "mw`©‡Z PÆMÖvg", "mw`©‡Z PÆMÖvg"),
            ("৳৫০, ১২টা।", "$50, 12Uv|", "$50, 12Uv|"),
        ] {
            for (fonts, bijoy) in [(Fonts::Newer, newer), (Fonts::Older, older)] {
                assert_eq!(from_unicode(text, fonts), Converted { text: bijoy.into(), unknown: vec![] }, "{text}");
                assert_eq!(read(bijoy), text, "{bijoy}");
            }
        }
    }

    #[test]
    fn shows_a_hasanta_where_there_is_no_conjunct() {
        for (text, bijoy) in [
            ("উৎসব ব্ক", "Drme e&K"),
            ("ফ্টে র্ত্সি", "d&‡U Z©&wm"),
            // One that the writer asked for is kept apart from a conjunct.
            ("উদ্‌যাপন", "D`&hvcb"),
            ("ক্‌ষ", "K&l"),
            ("বাক্ ", "evK& "),
        ] {
            assert_eq!(from_unicode(text, Fonts::Newer).text, bijoy);
            assert_eq!(read(bijoy), text);
        }
        // Others type the ে before both letters, and the reph after both.
        assert_eq!(read("‡d&U wg& Z&m©v g&œ"), "ফ্টে মি্ র্ত্সা ম্ন");
    }

    #[test]
    fn takes_other_ways_to_write_unicode() {
        let same = |a: &str, b: &str| {
            assert_eq!(from_unicode(a, Fonts::Newer), from_unicode(b, Fonts::Newer), "{a} {b}");
        };
        same("বড\u{09BC} গাঢ\u{09BC} সময\u{09BC}", "ব\u{09DC} গা\u{09DD} সম\u{09DF}");
        same("ক\u{09C7}\u{09BE}ল ম\u{09C7}\u{09D7}", "কোল মৌ");
        same("র\u{200C}্যাব", "র\u{200D}্যাব");
        same("ত্\u{200D}", "ৎ");
        same("ক্\u{200D}ষ", "ক্ষ");
        assert_eq!(from_unicode("াি ে ্ক", Fonts::Newer).text, "vw † &K");
    }

    #[test]
    fn punctuation_does_not_become_letters() {
        let text = "“ক” ‘খ’ — গ";
        for fonts in [Fonts::Newer, Fonts::Older] {
            assert_eq!(from_unicode(text, fonts).text, "ÒKÓ ÔLÕ Ñ M");
        }
        assert_eq!(read("ÒKÓ ÔLÕ Ñ M"), text);
        // Word puts real ones into Bijoy text too.
        assert_eq!(read("“Avwg” ‘Zzwg’ – K… • M"), "“আমি” ‘তুমি’ – কৃ • গ");
        assert_eq!(read("ej‡jb… 40° 3 × 4 © 2020"), "বললেন… ৪০° ৩ × ৪ © ২০২০");
        assert_eq!(from_unicode("ক…–", Fonts::Newer).text, "K...Ñ");
    }

    #[test]
    fn leaves_unicode_and_layout_alone() {
        assert_eq!(read("আমি  Avwg\t(আমি)\r\n\r\nK\u{A0}Avwg "), "আমি  আমি\t(আমি)\r\n\r\nক\u{A0}আমি ");
        assert_eq!(from_unicode("Hello, World 5% \r\n\tক", Fonts::Newer).text, "Hello, World 5% \r\n\tK");
        assert_eq!(read("৳500 (৳৫০০)"), "৳৫০০ (৳৫০০)");
        assert_eq!(read("Z\u{87}\u{A9} m¤\u{9A}"), read("Z‡© m¤š"));
    }

    #[test]
    fn reports_what_it_cannot_convert() {
        let got = to_unicode("K€ Ž→ L€");
        assert_eq!((got.text.as_str(), got.unknown), ("ক€ Ž→ খ€", vec!['€', 'Ž', '→']));
        let got = from_unicode("৫×৩ café R&D ৰ ×", Fonts::Newer);
        assert_eq!((got.text.as_str(), got.unknown), ("5×3 café R&D ৰ ×", vec!['×', 'é', '&', 'ৰ']));
    }

    /// Numbers that look random but are the same each time.
    fn numbers() -> impl FnMut(usize) -> usize {
        let mut state = 1u64;
        move |below| {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (state >> 33) as usize % below
        }
    }

    /// The letters and signs in a text, without joins and order.
    fn atoms(text: &str) -> Vec<char> {
        let mut out = Vec::new();
        for c in text.chars() {
            match c {
                'ো' => out.extend(['ে', 'া']),
                'ৌ' => out.extend(['ে', '\u{09D7}']),
                'আ' => out.extend(['অ', 'া']),
                HASANTA | ZWNJ | ZWJ => {}
                _ => out.push(c),
            }
        }
        out.sort_unstable();
        out
    }

    #[test]
    fn loses_nothing_of_bijoy() {
        let mut number = numbers();
        let all: Vec<char> = (0x21u8..=0xFF)
            .map(|b| from_latin1(b as char))
            .filter(|&c| !c.is_whitespace() && !"ÒÓÔÕÑ".contains(c))
            .collect();
        for _ in 0..60_000 {
            let word: Vec<char> = (0..1 + number(8)).map(|_| all[number(all.len())]).collect();
            let text = read(&word.iter().collect::<String>());
            let mut left = atoms(&text);
            let mut take = |of: &[char]| {
                let mut rest = left.clone();
                let had = of.iter().all(|a| rest.iter().position(|b| a == b).map(|k| rest.remove(k)).is_some());
                if had {
                    left = rest;
                }
                had
            };
            // First those that stay what they are, then those that may also be
            // kept, having no letter to hang on.
            let meanings: Vec<_> = (0..word.len()).map(|i| (word[i], meaning(&word, i))).collect();
            for (c, _) in meanings.iter().filter(|m| m.1.is_none()) {
                assert!(take(&[*c]), "{c} of {word:?} in {text}");
            }
            for (c, drawn) in meanings.iter().filter_map(|m| m.1.map(|t| (m.0, t))) {
                assert!(take(&[c]) || take(&atoms(drawn)), "{c} of {word:?} in {text}");
            }
            assert!(left.is_empty(), "{left:?} more in {text} than in {word:?}");
        }
    }

    #[test]
    fn loses_nothing_of_unicode() {
        let mut number = numbers();
        let letters: Vec<char> =
            ('ক'..='হ').filter(|&c| is_consonant(c)).chain("\u{09DC}\u{09DD}\u{09DF}".chars()).collect();
        for _ in 0..60_000 {
            // Clusters of up to four letters, with or without a sign.
            let mut text = String::from("ক");
            for _ in 0..1 + number(3) {
                for k in 0..1 + number(4) {
                    text.extend((k > 0).then_some(HASANTA));
                    text.push(letters[number(letters.len())]);
                }
                text.extend("ািীুূৃেৈোৌ".chars().nth(number(14)));
                text.extend(['ঁ', 'ং'].get(number(8)));
            }
            for fonts in [Fonts::Newer, Fonts::Older] {
                let bijoy = from_unicode(&text, fonts).text;
                assert!(
                    bijoy.chars().all(|c| c.is_ascii() || c as u32 > 0x9F && c <= 'ÿ' || CP1252.contains(c)),
                    "{bijoy}"
                );
                let back = read(&bijoy);
                assert_eq!(atoms(&back), atoms(&text), "{text} {bijoy} {back}");
            }
        }
    }

    #[test]
    fn takes_anything() {
        let mut number = numbers();
        let some: Vec<char> =
            "ে\u{09CD}\u{200D}\u{200C}রযত\u{09BC}\u{09D7}ঁ\u{980}\u{9FF}Kw†©&¨\u{85}\u{AD}“— \n😀\0".chars().collect();
        for _ in 0..30_000 {
            let mixed = |_| match number(3) {
                0 => some[number(some.len())],
                1 => char::from_u32(0x0980 + number(0x80) as u32).unwrap(),
                _ => char::from_u32(number(0x2200) as u32).unwrap(),
            };
            let text: String = (0..12).map(mixed).collect();
            to_unicode(&text);
            from_unicode(&text, Fonts::Newer);
            to_unicode(&from_unicode(&text, Fonts::Older).text);
        }
        // Long clusters take time in proportion.
        let long = "ক্".repeat(100_000);
        assert_eq!(read(&from_unicode(&long, Fonts::Newer).text).len(), long.len());
    }
}
