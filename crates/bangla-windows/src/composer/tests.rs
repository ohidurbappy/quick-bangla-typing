use super::*;
use bangla_core::units::normalize;

/// A composer in front of a text box that does what an app would.
struct Desk {
    composer: Composer,
    engine: Engine,
    text: String,
    /// Keys the app believes are down.
    down: Vec<u16>,
    ctrl: bool,
    /// Complete what is typed, and select the rest, like an address bar.
    completes: bool,
    completion: &'static str,
}

const SPACE: u16 = 0x20;

fn desk() -> Desk {
    let engine = Engine::new(crate::MODEL).unwrap();
    Desk {
        composer: Composer::new(true, true),
        engine,
        text: String::new(),
        down: vec![],
        ctrl: false,
        completes: false,
        completion: "",
    }
}

fn code(key: Key) -> u16 {
    match key {
        Key::Char(c) | Key::Injected(c) => c.to_ascii_uppercase() as u16,
        Key::Space => SPACE,
        Key::Enter => 1,
        Key::Tab => 2,
        Key::Escape => 3,
        Key::Backspace => 4,
        Key::Up => 5,
        Key::Down => 6,
        Key::Modifier => 7,
        Key::Neutral => 8,
        Key::Other => 9,
    }
}

impl Desk {
    fn write(&mut self, text: &str) {
        self.text += text;
        let word = self.text.rsplit(' ').next().unwrap();
        let known = self.completes && !word.is_empty();
        self.completion = if known { "amity.example".strip_prefix(word).unwrap_or("") } else { "" };
    }

    fn app_key(&mut self, key: Key) {
        match key {
            Key::Backspace if !self.completion.is_empty() => self.completion = "",
            Key::Neutral => {}
            _ if self.ctrl => self.text += "[ctrl]",
            Key::Char(c) | Key::Injected(c) => self.text.push(c),
            Key::Space => self.text.push(' '),
            Key::Enter => self.text.push('\n'),
            Key::Tab => self.text.push('\t'),
            Key::Backspace => drop(self.text.pop()),
            Key::Up => self.text += "[up]",
            Key::Other => self.text += "[other]",
            Key::Escape => self.text += "[esc]",
            _ => {}
        }
    }

    fn apply(&mut self, reaction: &Reaction, key: Key) {
        for out in &reaction.send {
            match out {
                Out::Text(t) => self.write(t),
                Out::Backspace => self.app_key(Key::Backspace),
                Out::Key => self.app_key(key),
            }
        }
    }

    fn down_as(&mut self, key: Key, toggle: bool) -> Reaction {
        let code = code(key);
        let already_down = self.down.contains(&code);
        let chord = self.ctrl;
        let k = KeyDown { code, key, chord, toggle, already_down };
        let reaction = self.composer.key_down(k, &mut self.engine);
        self.apply(&reaction, key);
        if !reaction.swallow {
            self.app_key(key);
            if !already_down {
                self.down.push(code);
            }
        }
        reaction
    }

    fn down(&mut self, key: Key) -> Reaction {
        self.down_as(key, false)
    }

    fn up(&mut self, key: Key) -> bool {
        let code = code(key);
        let swallowed = self.composer.key_up(code);
        let seen = self.down.iter().position(|&c| c == code);
        assert_eq!(swallowed, seen.is_none(), "the app must see the release of {key:?} iff it saw the press");
        seen.map(|i| self.down.remove(i));
        swallowed
    }

    fn press(&mut self, key: Key) -> Reaction {
        let reaction = self.down(key);
        self.up(key);
        reaction
    }

    fn toggle(&mut self) {
        self.down_as(Key::Space, true);
        self.up(Key::Space);
    }

    fn type_keys(&mut self, keys: &str) -> &mut Self {
        for c in keys.chars() {
            self.press(match c {
                ' ' => Key::Space,
                '\n' => Key::Enter,
                '\t' => Key::Tab,
                '<' => Key::Backspace,
                '_' => Key::Down,
                '~' => Key::Escape,
                c => Key::Char(c),
            });
        }
        self
    }

    fn items(&mut self) -> Vec<String> {
        match self.composer.view(&self.engine) {
            View::Word { items, .. } => items.into_iter().map(|i| i.text).collect(),
            _ => vec![],
        }
    }

    fn next(&mut self) -> Vec<String> {
        match self.composer.view(&self.engine) {
            View::Next(words) => words,
            _ => vec![],
        }
    }
}

fn typed(keys: &str) -> String {
    desk().type_keys(keys).text.clone()
}

#[test]
fn a_sentence() {
    assert_eq!(typed("ami tomake bhalobashi "), normalize("আমি তোমাকে ভালোবাসি "));
}

#[test]
fn letters_show_until_the_word_replaces_them() {
    let mut d = desk();
    d.type_keys("ok, a");
    assert_eq!(d.press(Key::Char('m')).send, [Out::Text("m".into())]);
    d.type_keys("i");
    assert_eq!(d.text, format!("{} ami", typed("ok,")));
    d.press(Key::Tab);
    assert_eq!(d.text, format!("{} আমি", typed("ok,")));

    let mut d = desk();
    d.type_keys("ami");
    let View::Word { roman, items, selected } = d.composer.view(&d.engine) else { panic!() };
    assert_eq!((roman.as_str(), items[0].text.as_str(), selected), ("ami", "আমি", 0));
    assert!(!items[0].completion);
}

#[test]
fn enter_ends_the_word_and_is_still_an_enter() {
    let mut d = desk();
    d.type_keys("ami");
    let r = d.press(Key::Enter);
    assert!(r.swallow);
    assert_eq!(r.send[r.send.len() - 2..], [Out::Text("আমি".into()), Out::Key]);
    assert_eq!(d.text, "আমি\n");
}

#[test]
fn punctuation_and_digits() {
    assert_eq!(typed("ami."), "আমি।");
    assert_eq!(typed("ami, "), "আমি, ");
    assert_eq!(typed("12.50 $"), "১২.৫০ ৳");
    assert_eq!(typed("ami?"), "আমি?");
    assert_eq!(typed("ami... tumi."), "আমি... তুমি।");
    let mut d = desk();
    d.type_keys("ami");
    assert_eq!(d.press(Key::Char(',')).send, [replace("ami", "আমি"), vec![Out::Key]].concat());
    // 8, 9 and 0 pick nothing, so they are digits.
    assert_eq!(typed("ami9"), "আমি৯");
}

#[test]
fn digits_pick_while_composing() {
    let mut d = desk();
    d.type_keys("ali");
    let items = d.items();
    d.type_keys("3");
    assert_eq!(d.text, items[2]);
}

#[test]
fn arrows_move_the_highlight_and_wrap() {
    let mut d = desk();
    d.type_keys("ali_");
    let items = d.items();
    d.type_keys(" ");
    assert_eq!(d.text, format!("{} ", items[1]));

    let mut d = desk();
    d.type_keys("ali");
    let items = d.items();
    d.press(Key::Up);
    d.type_keys("\t");
    assert_eq!(&d.text, items.last().unwrap());

    // Another letter is another list.
    let mut d = desk();
    d.type_keys("al_i");
    assert!(matches!(d.composer.view(&d.engine), View::Word { selected: 0, .. }));
}

#[test]
fn arrows_belong_to_the_app_otherwise() {
    let mut d = desk();
    d.type_keys("ami ");
    d.press(Key::Up);
    assert_eq!(d.text, "আমি [up]");
}

#[test]
fn tab_adds_nothing() {
    assert_eq!(typed("ami\t"), "আমি");
    assert_eq!(typed("\t"), "\t");
}

#[test]
fn escape_leaves_english() {
    let mut d = desk();
    let r = d.type_keys("office").press(Key::Escape);
    assert_eq!(d.text, "office");
    assert!(r.swallow && r.send.is_empty() && !r.learned);
    assert_eq!(d.engine.export_user(), "");
}

#[test]
fn backspace_edits_the_word_first() {
    assert_eq!(typed("amix< "), "আমি ");
    assert_eq!(typed("ami am<<<"), "আমি");
    let mut d = desk();
    d.type_keys("a<");
    assert_eq!(d.composer.view(&d.engine), View::Hidden);
}

#[test]
fn only_what_differs_is_replaced() {
    let text = |t: &str| Out::Text(t.into());
    let back = Out::Backspace;
    assert_eq!(replace("ab", "আ"), [text("q"), back.clone(), back.clone(), back.clone(), text("আ")]);
    assert_eq!(replace("ab", "a"), [text("q"), back.clone(), back.clone()]);
    assert_eq!(replace("a^", "a^b"), [text("b")]);
    assert_eq!(replace("ab", "ab"), []);
}

#[test]
fn completions_of_the_app_do_not_get_in_the_way() {
    let mut d = desk();
    d.completes = true;
    d.type_keys("am");
    assert_eq!((d.text.as_str(), d.completion), ("am", "ity.example"));
    d.type_keys(" ");
    assert_eq!(d.text, typed("am "));
    // Backspace takes a letter, not just the completion.
    d.type_keys("ami<");
    assert_eq!(d.text, format!("{}am", typed("am ")));
    assert_eq!(d.composer.roman, "am");
}

#[test]
fn a_word_follows_the_letters_to_another_field() {
    let mut d = desk();
    d.type_keys("am");
    let (version, epoch) = (d.composer.version(), d.composer.epoch());
    d.composer.follow();
    // The popup moves, and the field is checked for a password.
    assert!(d.composer.version() != version && d.composer.epoch() != epoch);
    d.type_keys("i ");
    assert_eq!(d.text, "আমি ");
}

#[test]
fn held_backspace_crosses_from_word_to_text() {
    let mut d = desk();
    d.type_keys("ami am");
    for _ in 0..4 {
        d.down(Key::Backspace);
    }
    // Two letters of the word, then the space and a sign of the text.
    assert_eq!(d.text, "আম");
    d.up(Key::Backspace);
}

#[test]
fn held_space_repeats() {
    let mut d = desk();
    d.type_keys("ami");
    for _ in 0..3 {
        d.down(Key::Space);
    }
    d.up(Key::Space);
    assert_eq!(d.text, "আমি   ");
}

#[test]
fn overlapping_keys_release_correctly() {
    let mut d = desk();
    d.down(Key::Char('a'));
    d.down(Key::Char('m'));
    assert!(d.up(Key::Char('a')));
    d.down(Key::Char('i'));
    assert!(d.up(Key::Char('m')));
    d.down(Key::Space);
    assert!(d.up(Key::Char('i')));
    d.up(Key::Space);
    assert_eq!(d.text, "আমি ");
}

#[test]
fn chords_go_through_after_the_word() {
    let mut d = desk();
    d.type_keys("ami");
    d.down(Key::Modifier);
    d.ctrl = true;
    assert_eq!(d.text, "আমি");
    assert!(!d.down(Key::Char('s')).swallow);
    // Ctrl is let go first, and S repeats without it.
    d.ctrl = false;
    d.up(Key::Modifier);
    assert!(!d.down(Key::Char('s')).swallow);
    d.up(Key::Char('s'));
    assert_eq!(d.text, "আমি[ctrl]s");
}

#[test]
fn a_letter_held_since_english_mode_stays_with_the_app() {
    let mut d = desk();
    d.toggle();
    d.down(Key::Char('w'));
    d.toggle();
    assert!(!d.down(Key::Char('w')).swallow);
    d.up(Key::Char('w'));
    assert_eq!(d.text, "ww");
}

#[test]
fn toggle() {
    let mut d = desk();
    d.type_keys("ami");
    d.toggle();
    assert!(!d.composer.is_on());
    assert_eq!(d.text, "আমি");
    d.type_keys("ok 1.\n");
    assert_eq!(d.text, "আমিok 1.\n");
    d.toggle();
    d.type_keys("ami ");
    assert_eq!(d.text, "আমিok 1.\nআমি ");
}

#[test]
fn holding_the_shortcut_switches_once_and_types_nothing() {
    let mut d = desk();
    d.down_as(Key::Space, true);
    d.down_as(Key::Space, true);
    // Ctrl is released before Space.
    d.down(Key::Space);
    assert!(d.up(Key::Space));
    assert!(!d.composer.is_on());
    assert_eq!(d.text, "");
}

#[test]
fn predictions_are_only_a_hint() {
    let mut d = desk();
    d.type_keys("ami tomake ");
    let next = d.next();
    assert!(!next.is_empty() && next.len() <= PREDICTIONS);
    for keys in [" ", "\n", "\t", "1"] {
        let mut d = desk();
        d.type_keys("ami tomake ");
        let before = d.text.clone();
        d.type_keys(keys);
        assert_eq!(d.text, format!("{before}{}", keys.replace('1', "১")));
        assert!(d.next().is_empty(), "{keys:?}");
    }
    // Shift on its own is the beginning of the next word, not a dismissal.
    d.press(Key::Neutral);
    assert_eq!(d.next(), next);
}

#[test]
fn clicking_a_prediction_writes_it_and_offers_more() {
    let mut d = desk();
    d.type_keys("ami tomake ");
    let word = d.next()[1].clone();
    let before = d.text.clone();
    let r = d.composer.pick(d.composer.version(), 1, &mut d.engine);
    d.apply(&r, Key::Neutral);
    assert_eq!(d.text, format!("{before}{word} "));
    assert!(r.learned);
    assert!(!d.next().is_empty());
}

#[test]
fn clicking_a_candidate() {
    let mut d = desk();
    d.type_keys("ali");
    let items = d.items();
    let version = d.composer.version();
    assert_eq!(d.composer.pick(version, 99, &mut d.engine), Reaction::default());
    let r = d.composer.pick(version, 2, &mut d.engine);
    d.apply(&r, Key::Neutral);
    assert_eq!(d.text, items[2]);
    // A click on a list that has changed since does nothing.
    d.type_keys("ali");
    assert_eq!(d.composer.pick(version, 2, &mut d.engine), Reaction::default());
}

#[test]
fn moving_away_leaves_the_letters_and_drops_the_context() {
    let mut d = desk();
    d.type_keys("ami tomak");
    assert!(d.composer.has_context());
    d.composer.reset();
    assert!(!d.composer.has_context());
    assert_eq!(d.composer.view(&d.engine), View::Hidden);
    assert_eq!(d.text, "আমি tomak");
    // Nothing is deleted at the new place.
    d.type_keys(" ");
    assert_eq!(d.text, "আমি tomak ");
}

#[test]
fn unknown_context_is_not_the_start_of_a_sentence() {
    let e = desk().engine;
    let start = e.model().start();
    assert_ne!(e.context(UNKNOWN).prev, start);
    assert_eq!(e.context("").prev, start);
    assert_eq!(e.context(&format!("{UNKNOWN}আমি। ")).prev, start);
    assert_eq!(e.context(&format!("{UNKNOWN}আমি তুমি ")), e.context("ok আমি তুমি "));
}

#[test]
fn context_is_bounded_and_still_right() {
    let mut d = desk();
    for _ in 0..100 {
        d.type_keys("ami tomake ");
    }
    assert!(d.composer.before.chars().count() <= 2 * MAX_BEFORE + UNKNOWN.len());
    assert_eq!(d.engine.context(&d.composer.before), d.engine.context("x আমি তোমাকে "));
}

#[test]
fn password_fields_get_plain_letters() {
    let mut d = desk();
    // The field is recognised only after the first letters.
    d.type_keys("Se");
    d.composer.protect();
    d.type_keys("cret 1.<$");
    assert_eq!(d.text, "Secret 1$");
    assert_eq!(d.composer.view(&d.engine), View::Hidden);
    // The next field may be another kind.
    d.type_keys("\tami ");
    assert_eq!(d.text, "Secret 1$\tআমি ");
}

#[test]
fn text_injected_by_other_programs_is_left_alone() {
    let mut d = desk();
    d.type_keys("ami");
    for c in "pass1".chars() {
        assert!(!d.press(Key::Injected(c)).swallow);
    }
    assert_eq!(d.text, "আমিpass1");
}

#[test]
fn other_keys_end_the_word_first() {
    let mut d = desk();
    d.type_keys("ami");
    d.press(Key::Other);
    assert_eq!(d.text, "আমি[other]");
    assert!(!d.composer.has_context());
}

#[test]
fn learning_can_be_switched_off() {
    let mut d = desk();
    d.composer.learning = false;
    assert!(!d.type_keys("ali").press(Key::Space).learned);
    assert_eq!(d.engine.export_user(), "");
    d.composer.learning = true;
    d.type_keys("ali2");
    assert_ne!(d.engine.export_user(), "");
}

#[test]
fn a_cat_on_the_keyboard() {
    let mut d = desk();
    for _ in 0..500 {
        d.down(Key::Char('g'));
    }
    d.up(Key::Char('g'));
    assert_eq!(d.composer.roman.len(), MAX_ROMAN);
    assert_eq!(d.text.len(), MAX_ROMAN);
    d.type_keys(" ");
    assert!(d.text.ends_with(' ') && !d.text.contains(['g', 'q']));
}

/// Whatever is pressed in whatever order, the app sees matched presses and
/// releases (checked in `Desk::up`) and nothing panics.
#[test]
fn random_keys() {
    let mut d = desk();
    let mut seed = 1u32;
    let mut random = |n: u32| {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (seed >> 16) % n
    };
    let keys = [
        Key::Char('a'),
        Key::Char('k'),
        Key::Char('i'),
        Key::Char('.'),
        Key::Char('2'),
        Key::Char('9'),
        Key::Char('^'),
        Key::Char('é'),
        Key::Space,
        Key::Enter,
        Key::Tab,
        Key::Escape,
        Key::Backspace,
        Key::Up,
        Key::Down,
        Key::Neutral,
        Key::Other,
        Key::Injected('q'),
    ];
    let mut held: Vec<Key> = vec![];
    for step in 0..6000 {
        let key = keys[random(keys.len() as u32) as usize];
        if random(3) == 0 {
            if let Some(key) = held.pop() {
                d.up(key);
            }
        } else {
            d.ctrl = random(12) == 0;
            d.down_as(key, key == Key::Space && d.ctrl);
            held.retain(|&k| k != key);
            held.push(key);
        }
        match random(200) {
            0 => d.composer.reset(),
            1 => d.composer.protect(),
            _ => {}
        }
        if step % 7 == 0 {
            d.composer.view(&d.engine);
        }
        // The letters of the word are in the text, whatever happened.
        assert!(d.text.ends_with(&d.composer.roman), "{:?} in {:?}", d.composer.roman, d.text);
        d.text = d.composer.roman.clone();
    }
}
