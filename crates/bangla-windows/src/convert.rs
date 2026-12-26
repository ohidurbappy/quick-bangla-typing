//! "Convert clipboard": what becomes of the copied text, and what the user is
//! told about it. Never the text itself: others may see the screen.

use crate::clipboard::{self, Problem};
use crate::MODEL;
use bangla_core::bijoy::{self, Converted, Fonts};
use bangla_core::Engine;
use std::sync::Mutex;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Conversion {
    BijoyToUnicode,
    UnicodeToBijoy(Fonts),
    BanglishToBangla,
}

/// What to tell the user.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    pub title: &'static str,
    pub text: String,
}

/// Waiting to be shown.
pub static REPORT: Mutex<Option<Report>> = Mutex::new(None);

/// Convert the text on the clipboard. Takes up to half a minute, and as long
/// again if the program it was copied from does not answer.
pub fn run(conversion: Conversion, learned: &str) -> Report {
    let outcome = clipboard::read(conversion.limit().0).and_then(|copied| {
        let Converted { text, unknown } = conversion.apply(&copied.text, learned);
        // Leaves pictures and formatting that were copied along.
        if text == copied.text {
            return Ok(None);
        }
        clipboard::replace(&copied, &text)?;
        Ok(Some(unknown.len()))
    });
    match outcome {
        Ok(Some(unknown)) => conversion.done(unknown),
        Ok(None) => conversion.nothing_to_do(),
        Err(problem) => conversion.failed(problem),
    }
}

impl Conversion {
    /// The longest text to take, in UTF-16 units and in words. Choosing Bangla
    /// words takes about a fifth of a millisecond per letter, the other
    /// conversions next to nothing.
    fn limit(self) -> (usize, &'static str) {
        match self {
            Conversion::BanglishToBangla => (100_000, "100,000"),
            _ => (5_000_000, "5 million"),
        }
    }

    fn apply(self, text: &str, learned: &str) -> Converted {
        match self {
            Conversion::BijoyToUnicode => bijoy::to_unicode(text),
            // The neighbour in the menu may have been meant.
            Conversion::UnicodeToBijoy(_) if !bijoy::has_bangla(text) => {
                Converted { text: text.into(), unknown: Vec::new() }
            }
            Conversion::UnicodeToBijoy(fonts) => bijoy::from_unicode(text, fonts),
            Conversion::BanglishToBangla => {
                // The other engine is busy with the keyboard.
                let mut engine = Engine::new(MODEL).expect("the built-in model is valid");
                engine.import_user(learned);
                Converted { text: engine.convert_prose(text), unknown: Vec::new() }
            }
        }
    }

    fn done(self, unknown: usize) -> Report {
        let (title, next) = match self {
            Conversion::BijoyToUnicode => (
                "Converted to Unicode",
                "Ready to paste. Any English in it was read as Bijoy too. The web page can keep English apart if you \
                 copy from Word.",
            ),
            Conversion::UnicodeToBijoy(Fonts::Newer) => (
                "Converted to Bijoy",
                "Paste it and choose a Bijoy font such as SutonnyMJ. If joined letters look wrong, convert for older \
                 fonts.",
            ),
            Conversion::UnicodeToBijoy(Fonts::Older) => (
                "Converted to Bijoy for older fonts",
                "Paste it and choose your older Bijoy font. If joined letters look wrong, use plain Unicode to Bijoy.",
            ),
            Conversion::BanglishToBangla => {
                ("Converted to Bangla", "Ready to paste. Read it through: some words can be meant in several ways.")
            }
        };
        let left = match unknown {
            0 => String::new(),
            1 => " 1 character could not be converted and is still there.".to_string(),
            // They are not counted any further.
            bijoy::MOST_UNKNOWN.. => {
                format!(
                    " {} or more different characters could not be converted and are still there.",
                    bijoy::MOST_UNKNOWN
                )
            }
            n => format!(" {n} different characters could not be converted and are still there."),
        };
        Report { title, text: format!("{next}{left}") }
    }

    fn nothing_to_do(self) -> Report {
        let what = match self {
            Conversion::BijoyToUnicode => "Bijoy text",
            Conversion::UnicodeToBijoy(_) => "Unicode Bangla",
            Conversion::BanglishToBangla => "Bangla in English letters",
        };
        let text = format!("No {what} was found in what you copied, so it was left as it is.");
        Report { title: "Nothing to convert", text }
    }

    fn failed(self, problem: Problem) -> Report {
        let (title, text) = match problem {
            Problem::NoText => ("Nothing to convert", "Copy some text first, then choose this again.".to_string()),
            Problem::NoAnswer => (
                "Not converted",
                "The program you copied from did not hand over the text. Copy it again, then choose this again."
                    .to_string(),
            ),
            Problem::TooLong => {
                ("The copied text is too long", format!("Convert it in parts of up to {} characters.", self.limit().1))
            }
            Problem::Private => (
                "Not converted",
                "The program you copied from marked this as private, so it was left alone.".to_string(),
            ),
            Problem::Busy => {
                ("The clipboard is in use", "Another program has not let go of it. Try again in a moment.".to_string())
            }
            Problem::Changed => {
                ("Not converted", "Something else was copied in the meantime, and that was left as it is.".to_string())
            }
            Problem::Refused => ("Not converted", "Windows did not take the result. Copy the text again.".to_string()),
        };
        Report { title, text }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Conversion; 4] = [
        Conversion::BijoyToUnicode,
        Conversion::UnicodeToBijoy(Fonts::Newer),
        Conversion::UnicodeToBijoy(Fonts::Older),
        Conversion::BanglishToBangla,
    ];

    #[test]
    fn reports_fit_a_balloon() {
        use Problem::*;
        for c in ALL {
            let mut reports = vec![c.done(0), c.done(1), c.done(bijoy::MOST_UNKNOWN), c.nothing_to_do()];
            reports.extend([NoText, NoAnswer, TooLong, Private, Busy, Changed, Refused].map(|p| c.failed(p)));
            for r in reports {
                // Longer text would be cut off: see szInfoTitle and szInfo.
                assert!(r.title.encode_utf16().count() < 64, "{r:?}");
                assert!(r.text.encode_utf16().count() < 256, "{r:?}");
            }
            assert!(!c.done(0).text.contains("could not"));
            assert!(c.done(1).text.contains(" 1 character could not"));
            assert!(c.done(199).text.contains(" 199 different characters could not"));
            assert!(c.done(200).text.contains(" 200 or more different characters could not"));
        }
    }

    #[test]
    fn says_how_much_is_allowed() {
        assert!(ALL[0].failed(Problem::TooLong).text.contains("5 million characters"));
        assert!(ALL[3].failed(Problem::TooLong).text.contains("100,000 characters"));
    }

    #[test]
    fn banglish_follows_the_user() {
        let c = Conversion::BanglishToBangla;
        assert_eq!(c.apply("ami tomake bhalobashi.\r\n", "").text, "আমি তোমাকে ভালোবাসি।\r\n");
        let mut engine = Engine::new(MODEL).unwrap();
        engine.learn("", "bhalobashi", "ভালবাসি");
        assert_eq!(c.apply("bhalobashi", &engine.export_user()).text, "ভালবাসি");
        assert_eq!(c.apply("আমি", "").text, "আমি");
    }
}
