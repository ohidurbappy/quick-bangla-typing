//! The engine with the shipped model.

use bangla_core::{Engine, Kind};
use std::sync::OnceLock;

const MODEL: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../model/bangla.model");

fn fresh() -> Engine {
    Engine::new(&std::fs::read(MODEL).unwrap()).expect("model parses")
}

fn engine() -> &'static Engine {
    static E: OnceLock<Engine> = OnceLock::new();
    E.get_or_init(fresh)
}

fn type_out(phrase: &str) -> String {
    let mut text = String::new();
    for w in phrase.split(' ') {
        if !text.is_empty() {
            text.push(' ');
        }
        text += &engine().suggest(&text, w, 7)[0].text;
    }
    text
}

#[test]
fn casual_typing() {
    for (roman, bangla) in [
        ("ami tomake bhalobashi", "আমি তোমাকে ভালোবাসি"),
        ("tumi kemon acho", "তুমি কেমন আছো"),
        ("onek dhonnobad", "অনেক ধন্যবাদ"),
        ("ajke khub gorom poreche", "আজকে খুব গরম পড়েছে"),
        ("tomar sathe kotha bolte chai", "তোমার সাথে কথা বলতে চাই"),
        ("ki obostha dosto", "কি অবস্থা দোস্ত"),
        ("sokal theke brishti hocche", "সকাল থেকে বৃষ্টি হচ্ছে"),
        ("eid mubarak", "ঈদ মুবারক"),
        ("amr kmn", "আমার কেমন"),
        ("office", "অফিস"),
        ("university", "ইউনিভার্সিটি"),
    ] {
        assert_eq!(type_out(roman), bangla_core::units::normalize(bangla), "{roman}");
    }
}

#[test]
fn converts_whole_text() {
    let e = engine();
    let bangla = bangla_core::units::normalize("আমি তোমাকে ভালোবাসি। ৫টা বই, ৩.৫ টাকা...\nতুমি কেমন আছো?");
    assert_eq!(e.convert("ami tomake bhalobashi. 5ta boi, 3.5 taka...\ntumi kemon acho?"), bangla);
    assert_eq!(e.convert(&bangla), bangla);
    assert_eq!(e.convert(""), "");
}

#[test]
fn context_changes_the_order() {
    let rank =
        |before: &str, typed: &str, want: &str| engine().suggest(before, typed, 7).iter().position(|s| s.text == want);
    // The same key press means a counter after a number, a pronoun elsewhere.
    assert_eq!(rank("৫", "ta", "টা"), Some(0));
    assert_ne!(rank("আমি ", "ta", "টা"), Some(0));
}

#[test]
fn capitals_choose_the_letter() {
    assert_eq!(engine().suggest("", "Taka", 7)[0].text, "টাকা");
    assert!(engine().suggest("", "Dal", 7)[0].text.starts_with('ড'));
}

#[test]
fn first_is_never_a_completion_and_literal_is_always_there() {
    for w in ["a", "k", "bang", "bangl", "xyzzy", "Taka", "qqqq", "mrrr", "o", "^", "`"] {
        for max in [1, 3, 7] {
            let list = engine().suggest("", w, max);
            assert!(!list.is_empty() && list.len() <= max, "{w} {max}");
            assert_ne!(list[0].kind, Kind::Completion, "{w}");
            assert_eq!(list[0].text, engine().suggest("", w, 7)[0].text, "{w} {max}");
            assert!(max == 1 || list.iter().any(|s| s.kind == Kind::Literal), "{w}");
        }
    }
}

#[test]
fn completes() {
    let list = engine().suggest("", "bangla", 7);
    assert!(list.iter().any(|s| s.kind == Kind::Completion && s.text == "বাংলাদেশ"), "{list:?}");
}

#[test]
fn learns_a_choice_and_survives_a_round_trip() {
    let mut e = fresh();
    let second = e.suggest("", "ali", 7).into_iter().filter(|s| s.kind != Kind::Completion).nth(1).unwrap().text;
    for _ in 0..3 {
        e.learn("", "ali", &second);
    }
    assert_eq!(e.suggest("", "ali", 7)[0].text, second);

    // A word no dictionary has.
    let name = "ঝিংটুকলি";
    assert!(!e.knows(name));
    e.learn("আমার নাম ", "jhingtukoli", name);
    assert_eq!(e.suggest("", "jhingtukoli", 7)[0].text, name);
    assert!(e.suggest("", "jhingtu", 7).iter().any(|s| s.text == name));
    assert_eq!(e.predict("আমার নাম ", 5)[0], name);

    let saved = e.export_user();
    let mut other = fresh();
    other.import_user(&saved);
    assert_eq!(other.export_user(), saved);
    assert_eq!(other.suggest("", "ali", 7)[0].text, second);
    assert_eq!(other.suggest("", "jhingtukoli", 7)[0].text, name);

    other.forget(name);
    assert!(other.suggest("", "jhingtu", 7).iter().all(|s| s.text != name));
    other.import_user("garbage\n1\tx\tw\tz\n\n9\t9\n");
    assert_eq!(other.suggest("", "ali", 7)[0].text, engine().suggest("", "ali", 7)[0].text);
}

#[test]
fn hostile_input_is_harmless() {
    let e = engine();
    let long = "bhalobasha".repeat(100);
    for typed in ["", "ক", "a b", "১২", "💥", "a\0b", long.as_str(), "```", "^^^^^^", &"o".repeat(40), &"ng".repeat(20)]
    {
        for before in ["", "।", "💥", "\u{200D}", "ক্", &"আমি ".repeat(500)] {
            e.suggest(before, typed, 7);
            e.predict(before, 5);
        }
    }
    let good = std::fs::read(MODEL).unwrap();
    assert!(Engine::new(b"").is_none());
    assert!(Engine::new(&good[..good.len() / 2]).is_none());
}
