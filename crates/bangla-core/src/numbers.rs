//! Numbers as they are written in Bangla: digits, lakhs and crores, and words.

/// 0 to 99 in words, ten to a line: the only place where they are spelled.
///
/// Where spellings compete, this has the one best supported in Bangladesh:
/// বিশ, not কুড়ি, and -ো in এগারো to আঠারো. উনত্রিশ to উননব্বই have the short
/// উ of উনিশ and of the Bangla Academy's rule for words that are not taken
/// from Sanskrit, though many laws print ঊনষাট.
#[rustfmt::skip]
const WORDS: [&str; 100] = [
    "শূন্য", "এক", "দুই", "তিন", "চার", "পাঁচ", "ছয়", "সাত", "আট", "নয়",
    "দশ", "এগারো", "বারো", "তেরো", "চৌদ্দ", "পনেরো", "ষোলো", "সতেরো", "আঠারো", "উনিশ",
    "বিশ", "একুশ", "বাইশ", "তেইশ", "চব্বিশ", "পঁচিশ", "ছাব্বিশ", "সাতাশ", "আটাশ", "উনত্রিশ",
    "ত্রিশ", "একত্রিশ", "বত্রিশ", "তেত্রিশ", "চৌত্রিশ", "পঁয়ত্রিশ", "ছত্রিশ", "সাঁইত্রিশ", "আটত্রিশ", "উনচল্লিশ",
    "চল্লিশ", "একচল্লিশ", "বিয়াল্লিশ", "তেতাল্লিশ", "চুয়াল্লিশ", "পঁয়তাল্লিশ", "ছেচল্লিশ", "সাতচল্লিশ", "আটচল্লিশ", "উনপঞ্চাশ",
    "পঞ্চাশ", "একান্ন", "বায়ান্ন", "তিপ্পান্ন", "চুয়ান্ন", "পঞ্চান্ন", "ছাপ্পান্ন", "সাতান্ন", "আটান্ন", "উনষাট",
    "ষাট", "একষট্টি", "বাষট্টি", "তেষট্টি", "চৌষট্টি", "পঁয়ষট্টি", "ছেষট্টি", "সাতষট্টি", "আটষট্টি", "উনসত্তর",
    "সত্তর", "একাত্তর", "বাহাত্তর", "তিয়াত্তর", "চুয়াত্তর", "পঁচাত্তর", "ছিয়াত্তর", "সাতাত্তর", "আটাত্তর", "উনআশি",
    "আশি", "একাশি", "বিরাশি", "তিরাশি", "চুরাশি", "পঁচাশি", "ছিয়াশি", "সাতাশি", "আটাশি", "উননব্বই",
    "নব্বই", "একানব্বই", "বিরানব্বই", "তিরানব্বই", "চুরানব্বই", "পঁচানব্বই", "ছিয়ানব্বই", "সাতানব্বই", "আটানব্বই", "নিরানব্বই",
];

/// Words that mean only that the number is money. The longer of two that start
/// alike comes first: the point in "Tk.500" belongs to "Tk".
const TAKA: [&str; 6] = ["৳", "টাকা", "taka", "tk.", "tk", "bdt"];

/// Below a crore crore crore, beyond which the words can no longer be followed.
const MAX_DIGITS: usize = 21;

/// Every ASCII digit as a Bangla one, except in emoji such as 1️⃣. The rest of the
/// text stays as it is.
pub fn bangla_digits(text: &str) -> String {
    let digit = |(i, c): (usize, char)| match c {
        '0'..='9' if keycap(&text[i + 1..]) == 0 => shift_digit(c, '0', '০'),
        _ => c,
    };
    text.char_indices().map(digit).collect()
}

/// The reverse.
pub fn english_digits(text: &str) -> String {
    text.chars().map(|c| shift_digit(c, '০', '0')).collect()
}

fn shift_digit(c: char, from: char, to: char) -> char {
    let digit = (c as u32).checked_sub(from as u32).filter(|&d| d < 10);
    digit.and_then(|d| char::from_u32(to as u32 + d)).unwrap_or(c)
}

/// Length of what makes an emoji of the digit before it, at the start of `after`.
pub(crate) fn keycap(after: &str) -> usize {
    ["\u{FE0F}\u{20E3}", "\u{20E3}"].iter().find(|k| after.starts_with(**k)).map_or(0, |k| k.len())
}

/// Whether this counts something. নয় is more often "is not".
pub(crate) fn is_word(word: &str) -> bool {
    word != WORDS[9] && WORDS[1..].contains(&word)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lakh {
    /// লক্ষ
    Lokkho,
    /// লাখ
    Lakh,
}

/// A number exactly as written: never a float, which would change amounts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Number {
    negative: bool,
    /// ASCII digits without leading zeros, "0" at least.
    whole: String,
    /// The digits after the point, as written. Empty if there is no point.
    fraction: String,
}

impl Number {
    /// `None` for anything that is not clearly one number.
    pub fn parse(text: &str) -> Option<Number> {
        // Someone who mixes ৪ with 8 or ৭ with 9 has probably mistyped.
        if text.contains(|c: char| c.is_ascii_digit()) && text.contains(|c| ('০'..='৯').contains(&c)) {
            return None;
        }
        let text = english_digits(text).to_ascii_lowercase();
        let (sign, rest) = strip_sign(text.trim());
        let bare = TAKA.iter().find_map(|t| rest.strip_prefix(t));
        // The sign can come before or after ৳, but only once.
        let (sign, rest) = match (sign, bare) {
            (None, Some(bare)) => strip_sign(bare.trim_start()),
            _ => (sign, bare.map_or(rest, str::trim_start)),
        };
        let rest = TAKA.iter().find_map(|t| rest.strip_suffix(t)).map_or(rest, str::trim_end);
        let rest = rest.strip_suffix("/-").or_else(|| rest.strip_suffix("/=")).map_or(rest, str::trim_end);

        let (whole, fraction) = match rest.split_once('.') {
            Some((_, "")) => return None,
            Some(("", fraction)) => ("0".to_string(), fraction),
            Some((whole, fraction)) => (without_commas(whole)?, fraction),
            None => (without_commas(rest)?, ""),
        };
        if !all_digits(fraction) {
            return None;
        }
        let whole = match whole.trim_start_matches('0') {
            "" => "0".to_string(),
            digits => digits.to_string(),
        };
        let zero = whole == "0" && is_zero(fraction);
        Some(Number { negative: sign == Some('-') && !zero, whole, fraction: fraction.to_string() })
    }

    /// 1234567.5 as 12,34,567.5, in ASCII digits.
    pub fn grouped(&self) -> String {
        let mut out = String::from(if self.negative { "-" } else { "" });
        for (i, c) in self.whole.chars().enumerate() {
            let left = self.whole.len() - i;
            if i > 0 && left >= 3 && left % 2 == 1 {
                out.push(',');
            }
            out.push(c);
        }
        if !self.fraction.is_empty() {
            out.push('.');
            out += &self.fraction;
        }
        out
    }

    /// `None` if it is too large.
    pub fn words(&self, lakh: Lakh) -> Option<String> {
        let mut words = vec![];
        if self.negative {
            words.push("ঋণাত্মক".to_string());
        }
        words.push(whole_words(&self.whole, lakh)?);
        if !self.fraction.is_empty() {
            words.push("দশমিক".to_string());
            words.extend(self.fraction.bytes().map(|b| WORDS[usize::from(b - b'0')].to_string()));
        }
        Some(words.join(" "))
    }

    /// The amount as on a cheque: … টাকা … পয়সা মাত্র. `None` if it is not an
    /// amount of money (negative, or parts of a poisha) or too large.
    pub fn taka(&self, lakh: Lakh) -> Option<String> {
        let (poisha, rest) = self.fraction.split_at(self.fraction.len().min(2));
        if self.negative || !is_zero(rest) {
            return None;
        }
        // .5 is fifty poisha, .05 is five.
        let poisha = value(&format!("{poisha:0<2}"));
        let taka = whole_words(&self.whole, lakh)?;
        Some(match (self.whole.as_str(), poisha) {
            (_, 0) => format!("{taka} টাকা মাত্র"),
            ("0", _) => format!("{} পয়সা মাত্র", WORDS[poisha]),
            _ => format!("{taka} টাকা {} পয়সা মাত্র", WORDS[poisha]),
        })
    }
}

fn all_digits(text: &str) -> bool {
    text.bytes().all(|b| b.is_ascii_digit())
}

fn is_zero(digits: &str) -> bool {
    digits.bytes().all(|b| b == b'0')
}

/// Of a few digits.
fn value(digits: &str) -> usize {
    digits.bytes().fold(0, |n, b| n * 10 + usize::from(b - b'0'))
}

fn strip_sign(text: &str) -> (Option<char>, &str) {
    let mut chars = text.chars();
    match chars.next() {
        Some('-' | '−') => (Some('-'), chars.as_str()),
        Some('+') => (Some('+'), chars.as_str()),
        _ => (None, text),
    }
}

/// `None` unless the commas are where lakhs or thousands have them.
fn without_commas(whole: &str) -> Option<String> {
    let groups: Vec<&str> = whole.split(',').collect();
    let good = match groups[..] {
        [one] => !one.is_empty(),
        [first, ref middle @ .., last] => {
            // 0,123 may be how Europeans write 0.123.
            let grouped = |n| (1..=n).contains(&first.len()) && middle.iter().all(|g| g.len() == n);
            !first.starts_with('0') && last.len() == 3 && (grouped(2) || grouped(3))
        }
        [] => false,
    };
    (good && groups.iter().all(|g| all_digits(g))).then(|| groups.concat())
}

/// The number of crores is itself a number in words, so 10^12 is এক লক্ষ কোটি.
fn whole_words(digits: &str, lakh: Lakh) -> Option<String> {
    if digits.len() > MAX_DIGITS {
        return None;
    }
    if is_zero(digits) {
        return Some(WORDS[0].to_string());
    }
    let (crores, below) = digits.split_at(digits.len().saturating_sub(7));
    let below = value(below);
    let mut words = vec![];
    if !crores.is_empty() {
        words.push(whole_words(crores, lakh)? + " কোটি");
    }
    let lakh = match lakh {
        Lakh::Lokkho => " লক্ষ",
        Lakh::Lakh => " লাখ",
    };
    for (n, unit) in [
        (below / 100_000, lakh),
        (below / 1000 % 100, " হাজার"),
        // Joined, as in most printed text: একশত.
        (below / 100 % 10, "শত"),
        (below % 100, ""),
    ] {
        if n > 0 {
            words.push(format!("{}{unit}", WORDS[n]));
        }
    }
    Some(words.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn number(text: &str) -> Number {
        Number::parse(text).unwrap_or_else(|| panic!("{text}"))
    }

    fn words(text: &str) -> String {
        number(text).words(Lakh::Lokkho).unwrap()
    }

    fn taka(text: &str) -> String {
        number(text).taka(Lakh::Lokkho).unwrap()
    }

    /// The table once more, typed by last digit instead of in order, so that a
    /// word in the wrong place in either is found.
    const BY_LAST_DIGIT: [&str; 10] = [
        "শূন্য দশ বিশ ত্রিশ চল্লিশ পঞ্চাশ ষাট সত্তর আশি নব্বই",
        "এক এগারো একুশ একত্রিশ একচল্লিশ একান্ন একষট্টি একাত্তর একাশি একানব্বই",
        "দুই বারো বাইশ বত্রিশ বিয়াল্লিশ বায়ান্ন বাষট্টি বাহাত্তর বিরাশি বিরানব্বই",
        "তিন তেরো তেইশ তেত্রিশ তেতাল্লিশ তিপ্পান্ন তেষট্টি তিয়াত্তর তিরাশি তিরানব্বই",
        "চার চৌদ্দ চব্বিশ চৌত্রিশ চুয়াল্লিশ চুয়ান্ন চৌষট্টি চুয়াত্তর চুরাশি চুরানব্বই",
        "পাঁচ পনেরো পঁচিশ পঁয়ত্রিশ পঁয়তাল্লিশ পঞ্চান্ন পঁয়ষট্টি পঁচাত্তর পঁচাশি পঁচানব্বই",
        "ছয় ষোলো ছাব্বিশ ছত্রিশ ছেচল্লিশ ছাপ্পান্ন ছেষট্টি ছিয়াত্তর ছিয়াশি ছিয়ানব্বই",
        "সাত সতেরো সাতাশ সাঁইত্রিশ সাতচল্লিশ সাতান্ন সাতষট্টি সাতাত্তর সাতাশি সাতানব্বই",
        "আট আঠারো আটাশ আটত্রিশ আটচল্লিশ আটান্ন আটষট্টি আটাত্তর আটাশি আটানব্বই",
        "নয় উনিশ উনত্রিশ উনচল্লিশ উনপঞ্চাশ উনষাট উনসত্তর উনআশি উননব্বই নিরানব্বই",
    ];

    fn read_small(word: &str) -> u128 {
        let place = |row: &str| row.split(' ').position(|w| w == word);
        let (last, tens) = BY_LAST_DIGIT
            .iter()
            .enumerate()
            .find_map(|(i, r)| Some((i, place(r)?)))
            .unwrap_or_else(|| panic!("{word}"));
        (tens * 10 + last) as u128
    }

    /// As a person reads: every unit counts what came just before it, and
    /// কোটি everything so far.
    fn read(words: &str) -> u128 {
        let (mut total, mut small) = (0, 0);
        for word in words.split(' ') {
            match word {
                "কোটি" => (total, small) = ((total + small) * 10_000_000, 0),
                "লক্ষ" | "লাখ" => (total, small) = (total + small * 100_000, 0),
                "হাজার" => (total, small) = (total + small * 1000, 0),
                _ => match word.strip_suffix("শত") {
                    Some(hundreds) => total += read_small(hundreds) * 100,
                    None => small = read_small(word),
                },
            }
        }
        total + small
    }

    /// In poisha.
    fn read_taka(words: &str) -> u128 {
        let words = words.strip_suffix(" মাত্র").unwrap();
        match words.strip_suffix(" পয়সা") {
            Some(words) => match words.split_once(" টাকা ") {
                Some((taka, poisha)) => read(taka) * 100 + read(poisha),
                None => read(words),
            },
            None => read(words.strip_suffix(" টাকা").unwrap()) * 100,
        }
    }

    #[test]
    fn converts_digits_only() {
        assert_eq!(bangla_digits("ফোন 0123456789, x²"), "ফোন ০১২৩৪৫৬৭৮৯, x²");
        assert_eq!(english_digits("ফোন ০১২৩৪৫৬৭৮৯ ৳৴"), "ফোন 0123456789 ৳৴");
        // Emoji, with and without the sign that asks for a picture
        assert_eq!(
            bangla_digits("1\u{FE0F}\u{20E3} আমি 2, 12\u{20E3} 3\u{FE0F}"),
            "1\u{FE0F}\u{20E3} আমি ২, ১2\u{20E3} ৩\u{FE0F}"
        );
    }

    #[test]
    fn spells_as_the_engine_does() {
        for word in WORDS {
            assert_eq!(crate::units::normalize(word), word);
        }
    }

    #[test]
    fn parses_what_people_write() {
        for (text, grouped) in [
            ("0", "0"),
            ("007", "7"),
            ("১২৩৪৫৬৭.৫০", "12,34,567.50"),
            ("12,34,567.5", "12,34,567.5"),
            ("1,234,567", "12,34,567"),
            ("১,২৩৪", "1,234"),
            ("123,456", "1,23,456"),
            (" \u{A0}+৫\n", "5"),
            ("-5.0", "-5.0"),
            ("−৳ ৫", "-5"),
            ("৳-5", "-5"),
            ("-0.00", "0.00"),
            (".5", "0.5"),
            ("৳ ১,০০০/-", "1,000"),
            ("৫০০/=", "500"),
            ("৫০০ /-", "500"),
            ("Tk.500", "500"),
            ("Tk. 1,00,000.50", "1,00,000.50"),
            ("TK 500/-", "500"),
            ("BDT500", "500"),
            ("500 Tk.", "500"),
            ("৫০০ টাকা", "500"),
            ("500৳", "500"),
            ("১০০০০০০০০০০০০০০", "10,00,00,00,00,00,000"),
        ] {
            assert_eq!(number(text).grouped(), grouped, "{text}");
        }
    }

    #[test]
    fn refuses_what_is_not_clearly_a_number() {
        for text in [
            "",
            " ",
            "-",
            ".",
            "৳",
            "/-",
            "টাকা",
            "5.",
            "1.2.3",
            "1..2",
            "--5",
            "+-5",
            "-৳-5",
            "- 5",
            "5-",
            "12 34",
            "1 5",
            ",123",
            "123,",
            "1,23",
            "12,34",
            "1,2345",
            "1234,567",
            "1,,234",
            "123,45,678",
            "12,345,67",
            "1,23,45",
            "0,123",
            "1,234,56,789",
            "1.234,567",
            "1,2,345,678",
            "1e5",
            "0x10",
            "১২টি",
            "৫ লাখ",
            "12a",
            "৳৳5",
            "5/-/-",
            "5/",
            "5%",
            "½",
            "١٢",
            "১2",
            "8৪",
            "৫০০ টাকা ৫০",
            "nan",
            "inf",
            "১২/১২/২০২৬",
            "৫০০।",
        ] {
            assert_eq!(Number::parse(text), None, "{text}");
        }
    }

    #[test]
    fn groups_in_lakhs() {
        for (text, grouped) in [
            ("999", "999"),
            ("1000", "1,000"),
            ("99999", "99,999"),
            ("100000", "1,00,000"),
            ("9999999", "99,99,999"),
            ("10000000", "1,00,00,000"),
            ("-1234567890", "-1,23,45,67,890"),
        ] {
            assert_eq!(number(text).grouped(), grouped);
            assert_eq!(number(grouped), number(text));
        }
    }

    #[test]
    fn writes_words() {
        for (text, expected) in [
            ("0", "শূন্য"),
            ("100", "একশত"),
            ("1000", "এক হাজার"),
            ("1433", "এক হাজার চারশত তেত্রিশ"),
            ("1234567", "বারো লক্ষ চৌত্রিশ হাজার পাঁচশত সাতষট্টি"),
            ("10000000", "এক কোটি"),
            ("1000000000", "একশত কোটি"),
            ("1000000000000", "এক লক্ষ কোটি"),
            ("100000000000000", "এক কোটি কোটি"),
            ("0.5", "শূন্য দশমিক পাঁচ"),
            ("3.140", "তিন দশমিক এক চার শূন্য"),
            ("1.05", "এক দশমিক শূন্য পাঁচ"),
            ("-19", "ঋণাত্মক উনিশ"),
        ] {
            assert_eq!(words(text), expected);
        }
        assert_eq!(number("250000").words(Lakh::Lakh).unwrap(), "দুই লাখ পঞ্চাশ হাজার");
        assert_eq!(
            words("99,99,99,99,99,99,999"),
            "নয় কোটি নিরানব্বই লক্ষ নিরানব্বই হাজার নয়শত নিরানব্বই কোটি নিরানব্বই লক্ষ নিরানব্বই হাজার নয়শত নিরানব্বই"
        );
        assert!(number(&"9".repeat(21)).words(Lakh::Lokkho).is_some());
        assert_eq!(number(&"9".repeat(22)).words(Lakh::Lokkho), None);
        assert_eq!(number(&"9".repeat(22)).taka(Lakh::Lokkho), None);
    }

    #[test]
    fn writes_amounts() {
        for (text, expected) in [
            ("0", "শূন্য টাকা মাত্র"),
            ("0.00", "শূন্য টাকা মাত্র"),
            ("1.5", "এক টাকা পঞ্চাশ পয়সা মাত্র"),
            ("1.05", "এক টাকা পাঁচ পয়সা মাত্র"),
            ("1.50", "এক টাকা পঞ্চাশ পয়সা মাত্র"),
            ("0.05", "পাঁচ পয়সা মাত্র"),
            ("1.0", "এক টাকা মাত্র"),
            ("1.2500", "এক টাকা পঁচিশ পয়সা মাত্র"),
            ("৳ 1,234,567.89", "বারো লক্ষ চৌত্রিশ হাজার পাঁচশত সাতষট্টি টাকা উননব্বই পয়সা মাত্র"),
            ("৫০০/-", "পাঁচশত টাকা মাত্র"),
        ] {
            assert_eq!(taka(text), expected);
        }
        assert_eq!(number("300000").taka(Lakh::Lakh).unwrap(), "তিন লাখ টাকা মাত্র");
        for text in ["-1", "-0.5", "1.005", "1.234", "0.001"] {
            assert_eq!(number(text).taka(Lakh::Lokkho), None, "{text}");
        }
    }

    #[test]
    fn every_small_amount_reads_back() {
        for n in 0..100_000 {
            let text = format!("{}.{:02}", n / 100, n % 100);
            assert_eq!(read_taka(&taka(&text)), n, "{text}");
        }
    }

    /// The amounts around every power of ten, and many of each length.
    #[test]
    fn large_numbers_read_back() {
        let mut seed = 1u64;
        for length in 1..=21 {
            let ten = 10u128.pow(length - 1);
            let random = (0..3000).map(|_| {
                // xorshift
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                ten + u128::from(seed) * 1_000_003 % (ten * 9)
            });
            for n in random.chain([ten - 1, ten, ten + 1, ten * 5, ten * 9]) {
                let text = n.to_string();
                assert_eq!(read(&words(&text)), n);
                assert_eq!(read(&number(&text).words(Lakh::Lakh).unwrap()), n);
                assert_eq!(number(&number(&text).grouped()).words(Lakh::Lokkho).unwrap(), words(&text));
                let poisha = n % 100;
                assert_eq!(read_taka(&taka(&format!("{n}.{poisha:02}"))), n * 100 + poisha);
            }
        }
    }
}
