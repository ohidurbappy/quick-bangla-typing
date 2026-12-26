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
    // The digits of emoji
    assert_eq!(e.convert("1\u{FE0F}\u{20E3} dim, 12\u{20E3} 3"), "1\u{FE0F}\u{20E3} ডিম, ১2\u{20E3} ৩");
    assert_eq!(e.convert(""), "");
}

#[test]
fn long_text_is_judged_like_a_short_one() {
    let sentences = [
        "ami tomake bhalobashi kintu tumi bujhte paro na. ",
        "ajke 25 jon asbe, sobai ke bolo!\n",
        "ryab er ranking dekhe tara chole gelo   ",
        "kal sokale dhaka jabo... tarpor barite firbo? ",
        "জিংgalala বইta amar nijer. ",
        "jhingtukoli r tar bondhu ",
    ];
    let mut e = fresh();
    e.learn("আমি ", "tomake", "তুমাকে");
    e.learn("", "jhingtukoli", "ঝিংটুকলি");
    let mut text = String::new();
    for i in 0..60 {
        text += sentences[(i * i + i / 7) % sentences.len()];
    }
    // The slow way: every word by itself, with everything before it.
    let mut out = String::new();
    let mut rest = text.as_str();
    while !rest.is_empty() {
        let end = rest.find(|c| !Engine::is_word_char(c)).unwrap_or(rest.len());
        out += &if end > 0 { e.suggest(&out, &rest[..end], 7).swap_remove(0).text } else { String::new() };
        rest = &rest[end..];
        let other = rest.find(Engine::is_word_char).unwrap_or(rest.len());
        out += &e.convert(&rest[..other]);
        rest = &rest[other..];
    }
    assert_eq!(e.convert(&text), out);
}

fn check_prose(cases: &[(&str, &str)]) {
    let n = bangla_core::units::normalize;
    for (roman, bangla) in cases {
        assert_eq!(n(&engine().convert_prose(roman)), n(bangla), "{roman}");
    }
}

#[test]
fn prose_leaves_what_is_not_banglish() {
    for same in [
        "https://bn.wikipedia.org/wiki/Dhaka_(city)?a=b#c",
        "www.google.com",
        "prothomalo.com/a-b",
        "Google.com",
        "amazon.co.uk",
        "youtu.be/dQw4w9WgXcQ",
        "a.b+c@gmail.com",
        "@rahim_99",
        "#EidMubarak",
        "#ঈদ_mubarak",
        "report.pdf",
        "রিপোর্ট.pdf",
        "C:\\Users\\me\\ami.txt",
        "user_name",
        "2nd",
        "10k",
        "5GB",
        "mp3",
        "class10",
        "v2.0",
        ":D",
        ":-P",
        "xD",
        "T_T",
        "^_^",
        "<3",
        "e.g.",
        "A.K.M.",
        "don't",
    ] {
        assert_eq!(engine().convert_prose(same), same);
        // In a sentence, in brackets, and with its full stop.
        let text = engine().convert_prose(&format!("ami ({same}) dekhi, {same}\ntumi"));
        assert_eq!(text, format!("আমি ({same}) দেখি, {same}\nতুমি"));
    }
    for same in
        ["", " ", "\r\n", "5", "10:30", "💥", "SSC?", "আমি ভাত খাই. ড. রহিম 5 টাকা দিলেন...", "আমার 5 টাকা\n25.12.2024"]
    {
        let same = same.replace("SSC?", "আমি SSC. 5");
        assert_eq!(engine().convert_prose(&same), same);
    }
    check_prose(&[
        ("google.com e dekho.", "google.com এ দেখো।"),
        ("(https://a.b/c). ami", "(https://a.b/c)। আমি"),
        ("prothomalo.com-e", "prothomalo.com-এ"),
        ("BNP'r neta, SSC porikkha. COVID-19 er", "BNP'র নেতা, SSC পরীক্ষা। COVID-19 এর"),
        ("আমি যাই. ami jabo.\nআজ 5 টাকা.", "আমি যাই. আমি যাবো।\nআজ 5 টাকা."),
    ]);
}

#[test]
fn prose_reads_capitals() {
    check_prose(&[
        // Habit
        ("Tumi kemon acho? Ami Dhaka jabo. Tomar khobor ki", "তুমি কেমন আছো? আমি ঢাকা যাব। তোমার খবর কি"),
        ("Sob thik. Tar Dol", "সব ঠিক। তার দল"),
        // The fixed scheme, known by the capital inside a word
        ("amar baRi. Tumi Dal khao", "আমার বাড়ি। তুমি ডাল খাও"),
        ("amar baRi. BaRi jabo", "আমার বাড়ি। বাড়ি যাবো"),
        // Shouting, in which abbreviations have no vowels
        ("AMI TOMAKE BHALOBASHI. XYZ", "আমি তোমাকে ভালোবাসি। XYZ"),
        ("iPhone", "আইফোন"),
    ]);
}

#[test]
fn prose_reads_numbers_and_punctuation() {
    check_prose(&[
        ("5ta boi, 3.5 taka, $20, 50%", "৫টা বই, ৩.৫ টাকা, $২০, ৫০%"),
        ("7i march 10:30 e, 10:30am, 5 pm, 2kg", "৭ই মার্চ ১০:৩০ এ, ১০:৩০এএম, ৫ পিএম, ২কেজি"),
        ("amar 5. tumi 25.12.2024.", "আমার ৫। তুমি ২৫.১২.২০২৪।"),
        ("1. ami\n 2. tumi.\r\n3.ami", "১. আমি\n ২. তুমি।\r\n৩.আমি"),
        ("ami...tumi .. ki.tumi .5", "আমি...তুমি .. কি।তুমি .৫"),
        ("Mr. Khan, Md Karim, S. Alam. No. 5", "মি. খান, মো. করিম, S. আলম। নং ৫"),
        ("Rahim'er bari, bhai’er 'ami' `tumi`", "রহিমের বাড়ি, ভাইয়ের 'আমি' `তুমি`"),
        ("valo-mondo, e-mail, ami-i", "ভালো-মন্দ, ই-মেইল, আমি-ই"),
        ("ca^d uTheche", "চাঁদ উঠেছে"),
    ]);
}

#[test]
fn prose_keeps_numbers_whole() {
    check_prose(&[
        ("dam ১.৫ lakh taka", "দাম ১.৫ লাখ টাকা"),
        ("total ১,২০০.৫০ taka", "টোটাল ১,২০০.৫০ টাকা"),
        ("tarikh ১২.০৫.২০২৬ e program hobe", "তারিখ ১২.০৫.২০২৬ এ প্রোগ্রাম হবে"),
        ("৳১.৫ lakh, tumi .৫", "৳১.৫ লাখ, তুমি .৫"),
        ("ami ৫. tumi ৩.৫.\n২. ami", "আমি ৫। তুমি ৩.৫।\n২. আমি"),
        // Emoji
        ("1\u{FE0F}\u{20E3} dim\n2\u{20E3} alu", "1\u{FE0F}\u{20E3} ডিম\n2\u{20E3} আলু"),
        ("inbox 1\u{FE0F}\u{20E3}0\u{FE0F}\u{20E3} 10", "ইনবক্স 1\u{FE0F}\u{20E3}0\u{FE0F}\u{20E3} ১০"),
    ]);
}

#[test]
fn prose_reads_no_and_tk() {
    check_prose(&[
        ("ward no 12, road no 5", "ওয়ার্ড নং ১২, রোড নং ৫"),
        ("mobile no 01711000000", "মোবাইল নং ০১৭১১০০০০০০"),
        ("ward no. 5, no: ৫, no.7", "ওয়ার্ড নং ৫, নং: ৫, নং ৭"),
        ("flat no. B-12, phone no den", "ফ্ল্যাট নং B-12, ফোন নং দেন"),
        ("no problem vai", "নো প্রব্লেম ভাই"),
        ("Tk 500 dilam. tk nai", "টাকা ৫০০ দিলাম। টাকা নাই"),
        ("tk 1,200 lagbe, Tk.50, 65 tk/kg", "টাকা ১,২০০ লাগবে, টাকা ৫০, ৬৫ টাকা/কেজি"),
        ("5 pcs, 20 min, 2 lac, 7i", "৫ পিস, ২০ মিনিট, ২ লাখ, ৭ই"),
        ("5 no ward, 1no dokan", "৫ নং ওয়ার্ড, ১নং দোকান"),
        ("mirpur 10 no golchottor", "মিরপুর ১০ নং গোলচত্বর"),
        ("5 no road e. 2 no. ward, ৫ no. ward", "৫ নং রোড এ। ২ নং ওয়ার্ড, ৫ নং ওয়ার্ড"),
        ("ami 5 no.", "আমি ৫ নং।"),
        ("Road 5 no. Tumi eso", "রড ৫ নং। তুমি এসো"),
        ("room no AC, room no. AC-12", "রুম নো AC, রুম নং AC-12"),
        ("bkash no problem, 5 no problem", "বিকাশ নো প্রব্লেম, ৫ নো প্রব্লেম"),
        ("80 no paisi", "৮০ নম্বর পাইছি"),
        ("bkash no den, bkash no ta den", "বিকাশ নং দেন, বিকাশ নং টা দেন"),
        ("passport no AB1234, order no. AB-254", "পাসপোর্ট নং AB1234, অর্ডার নং AB-254"),
    ]);
}

#[test]
fn prose_knows_letters_from_words() {
    check_prose(&[
        ("B+ rokto lagbe", "B+ রক্ত লাগবে"),
        ("rokto lagbe B negative", "রক্ত লাগবে B নেগেটিভ"),
        ("b positive, ab- ar O+, A-", "b পজিটিভ, ab- আর O+, A-"),
        ("AB+ ROKTO", "AB+ রক্ত"),
        ("A) Dhaka B) Khulna C) Rajshahi", "A) ঢাকা B) খুলনা C) রাজশাহী"),
        ("a) Dhaka (b) Khulna ii) Rajshahi", "a) ঢাকা (b) খুলনা ii) রাজশাহী"),
        ("Q: tumi kemon? A. valo", "Q: তুমি কেমন? A. ভালো"),
        ("blok C, road 5", "ব্লক C, রোড ৫"),
        ("C++ shikhi, A/C ache", "C++ শিখি, A/C আছে"),
        ("size M, L? A, B ar C", "সাইজ M, L? A, B আর C"),
        ("Flat-A, A to Z", "ফ্ল্যাট-A, এ টু জেড"),
        // Words in chats
        ("R koto din? Ami R tumi", "আর কতো দিন? আমি আর তুমি"),
        ("K bolse? O jabe na (tumi o)", "কে বলছে? ও যাবে না (তুমি ও)"),
        ("U kemon acho? G vai", "ইউ কেমন আছো? জি ভাই"),
        ("T-shirt, X-ray, E-mail", "টি-শার্ট, এক্স-রে, ই-মেইল"),
        // In brackets as outside
        ("(rokto group B)", "(রক্ত গ্রুপ B)"),
        ("(rokto lagbe, group B)", "(রক্ত লাগবে, গ্রুপ B)"),
        ("rokto dorkar (group: B)", "রক্ত দরকার (গ্রুপ: B)"),
        ("(Flat C) e asen", "(ফ্ল্যাট C) এ আসেন"),
        ("(rokto A, B)", "(রক্ত A, B)"),
        ("(size M ache)", "(সাইজ M আছে)"),
        ("(rokto B negative)", "(রক্ত B নেগেটিভ)"),
        ("(ami R tumi)", "(আমি আর তুমি)"),
        // After what has letters, all of them are letters
        ("Block E, Road 5", "ব্লক E, রোড ৫"),
        ("Block A, Road 5", "ব্লক A, রোড ৫"),
        ("Vitamin E", "ভিটামিন E"),
        ("Vitamin A", "ভিটামিন A"),
        ("House 5, Road 3, Block E, Banasree", "হউজ ৫, রোড ৩, ব্লক E, বনশ্রী"),
        ("vitamin A, B, C, D, E", "ভিটামিন A, B, C, D, E"),
        ("Vitamin A, D, E, K", "ভিটামিন A, D, E, K"),
        ("Block R", "ব্লক R"),
        ("group O, plan E", "গ্রুপ O, প্ল্যান E"),
        // But these are words, also where all is in capitals
        ("AMI DHAKA E THAKI", "আমি ঢাকা এ থাকি"),
        ("BASA E ASO", "বাসা এ আসো"),
        ("E bochor fosol valo hoise", "এ বছর ফসল ভালো হইছে"),
        ("group K khulse, group I chai na", "গ্রুপ কে খুলছে, গ্রুপ আই চাই না"),
        // The usual spellings of blood groups
        ("B+ve rokto lagbe", "B+ve রক্ত লাগবে"),
        ("O+ve rokto lagbe", "O+ve রক্ত লাগবে"),
        ("AB-ve rokto lagbe", "AB-ve রক্ত লাগবে"),
        ("B (+ve) rokto lagbe", "B (+ve) রক্ত লাগবে"),
        ("b+ve ba o -ve", "b+ve বা o -ve"),
        ("amar rokter group b", "আমার রক্তের গ্রুপ b"),
        ("blood group ab", "ব্লাড গ্রুপ ab"),
    ]);
}

#[test]
fn prose_keeps_degrees_and_emoticons() {
    check_prose(&[
        ("B.Sc. pass, M.Sc in CSE", "B.Sc. পাস, M.Sc ইন CSE"),
        ("Ph.D. korche, m.phil. sesh, PhD", "Ph.D. করছে, m.phil. শেষ, PhD"),
        ("B. Sc. pass", "B. Sc. পাস"),
        ("M. Sc. in CSE", "M. Sc. ইন CSE"),
        ("Ph. D. korche", "Ph. D. করছে"),
        ("M. Phil. sesh", "M. Phil. শেষ"),
        ("D.Sc. pass", "D.Sc. পাস"),
        ("ami :'D onek moja =D", "আমি :'D অনেক মজা =D"),
        ("moja :’D =P 2+2 =4", "মজা :’D =P ২+২ =৪"),
    ]);
}

#[test]
fn prose_knows_everyday_english() {
    check_prose(&[
        ("Call 01711000000", "কল ০১৭১১০০০০০০"),
        ("amar number 01712-345678, call diyen", "আমার নাম্বার ০১৭১২-৩৪৫৬৭৮, কল দিয়েন"),
        ("price koto? size koto", "প্রাইস কতো? সাইজ কতো"),
        ("time nai. ok vai, ok bye", "টাইম নাই। ওকে ভাই, ওকে বাই"),
        ("I love you", "আই লাভ ইউ"),
        ("i miss you. vai i love you, tumi i bolo", "আই মিস ইউ। ভাই আই লাভ ইউ, তুমি ই বল"),
        ("haha moja paisi", "হাহা মজা পাইছি"),
        // These are Bangla as well.
        ("2020 sale", "২০২০ সালে"),
        ("mobile koto taka?", "মোবাইল কতো টাকা?"),
        ("vai mobile koto taka porbe", "ভাই মোবাইল কতো টাকা পর্বে"),
        ("mobile koto tk", "মোবাইল কতো টাকা"),
        // The endings of these words
        ("phone'er dam koto", "ফোনের দাম কতো"),
        ("mobile'er dam", "মোবাইলের দাম"),
        ("phone'r dam", "ফোনের দাম"),
        ("job'er, time’er", "জবের, টাইমের"),
        ("page'e, quality'te, quality'r", "পেজে, কোয়ালিটিতে, কোয়ালিটির"),
        ("phone'ta, phone'tar, bus'ke, 5 kg'r", "ফোনটা, ফোনটার, বাসকে, ৫ কেজির"),
        // The rest of these sentences is no better.
        ("but i don't know", "বুট আই don't নও"),
        ("but i dont know", "বুট আই ডোন্ট নও"),
        ("and i said", "এন্ড আই সাইড"),
        ("so i got it", "আসো আই গট ইট"),
    ]);
    // Written with the same characters as all else
    let text = engine().convert_prose("engr. Rahim share quality whatsapp walaikum");
    assert_eq!(text, bangla_core::units::normalize(&text));
    // It is for prose only: elsewhere the user sees the word and can choose.
    assert_ne!(engine().convert("call"), "কল");
}

#[test]
fn prose_knows_ta_from_ta() {
    check_prose(&[
        ("ki hocche ta jani na", "কি হচ্ছে তা জানি না"),
        ("dam koto ta janan", "দাম কতো তা জানান"),
        ("ki dorkar ta bolo", "কি দরকার তা বলো"),
        ("kobe porikkha ta janina", "কবে পরীক্ষা তা জানিনা"),
        ("eta sotto ta mani", "এটা সত্য তা মানি"),
        ("ami ta jani, se ta jane, eta noy ta jani", "আমি তা জানি, সে তা জানে, এটা নয় তা জানি"),
        ("ke asbe ta bolo", "কে আসবে তা বলো"),
        ("dui, ta jano? dorkar tin, ta bolo", "দুই, তা জানো? দরকার তিন, তা বলো"),
        // Things
        ("chele ta sundor", "ছেলে টা সুন্দর"),
        ("ei ta nibo, oi ta ki", "এই টা নিবো, ঐ টা কি"),
        ("ma ta kothay", "মা টা কোথায়"),
        ("dam ta koto? taka ta pathao", "দাম টা কতো? টাকা টা পাঠাও"),
        ("phone ta dao. mon ta kharap", "ফোন টা দাও। মন টা খারাপ"),
        ("koy ta baje", "কয় টা বাজে"),
        ("koto ta lagbe", "কত টা লাগবে"),
        ("dam ta janan", "দাম টা জানান"),
        ("5 ta boi, dui ta kolom, boi-ta", "৫ টা বই, দুই টা কলম, বই-টা"),
        // Hours, and people
        ("5 tar somoy, 10:30 tar bus", "৫ টার সময়, ১০:৩০ টার বাস"),
        ("20tar moddhe", "২০টার মধ্যে"),
        ("15:00 tar train, 14:30 tar bus", "১৫:০০ টার ট্রেন, ১৪:৩০ টার বাস"),
        ("100 tar moddhe 50 ta, 40 tar niche nai", "১০০ টার মধ্যে ৫০ টা, ৪০ টার নিচে নাই"),
        ("class 5 tar bon", "ক্লাস ৫ তার বোন"),
        ("2020 tar boi", "২০২০ তার বই"),
        ("roll 5 tar por, 12.05.2026 tar", "রোল ৫ তার পর, ১২.০৫.২০২৬ তার"),
    ]);
}

#[test]
fn long_rows_take_no_longer() {
    let e = engine();
    let start = std::time::Instant::now();
    for text in [
        "a'".repeat(10_000),
        "group A,".repeat(10_000),
        "R,".repeat(40_000),
        "b,".repeat(40_000),
        format!("a {}", "১.".repeat(40_000)),
        format!("a {}", "½.".repeat(40_000)),
    ] {
        e.convert_prose(&text);
    }
    // Far above what it takes, and far below what it took.
    assert!(start.elapsed().as_secs() < 30, "{:?}", start.elapsed());
}

#[test]
fn no_word_begins_with_a_reph() {
    let mut e = fresh();
    for (typed, want) in [("ryab", "র‍্যাব"), ("ranking", "র‍্যাঙ্কিং"), ("random", "র‍্যান্ডম")]
    {
        assert_eq!(e.suggest("", typed, 7)[0].text, want);
        assert_eq!(e.convert(typed), want);
        assert_eq!(e.convert_prose(typed), want);
    }
    // Both spellings are the same word, also where the lexicon has only the wrong one.
    for (a, b) in [("র‍্যাব ", "র্যাব "), ("র‍্যাডক্লিফ ", "র\u{200C}্যাডক্লিফ "), ("র‍্যামোস ", "র্যামোস ")]
    {
        assert_eq!(e.context(a), e.context(b));
        assert!(e.context(a).prev < e.model().start() && e.knows(a.trim()) && e.knows(b.trim()), "{a}");
    }

    // An earlier version may have learned them.
    e.import_user("3\t1\tw\tর্যাবটা\n3\t1\tp\tryabta\tর্যাবটা\n3\t2\tn\tর্যাব\tর্গ্যাল\n3\t2\tw\tর্গ্যাল\n");
    e.learn("", "rko", "র্ক");
    assert!(!e.export_user().split(['\t', '\n']).any(bangla_core::units::starts_with_reph), "{}", e.export_user());
    assert_eq!(e.suggest("", "ryabta", 7)[0].text, "র‍্যাবটা");
    let words =
        "r ry rya ryab ryabta ryaber rka rko rrka rrkoto rgyal rgyan rdo rdzong rtsan ryal ryapid rank ranking \
                 rally random radcliffe rjeke rnibason rngga";
    for typed in words.split_whitespace() {
        for before in ["", "আমি ", "র‍্যাব ", "(", "৫"] {
            for s in e.suggest(before, typed, 7) {
                assert!(!s.text.starts_with("র্"), "{before}{typed}: {}", s.text);
            }
        }
        assert!(!e.convert(typed).starts_with("র্"), "{typed}");
    }
    let m = e.model();
    for w in (0..m.word_count() as u32).step_by(40) {
        let next = e.predict(&(m.words.word_text(w) + " "), 9);
        assert!(!next.iter().any(|w| w.starts_with("র্")), "{next:?}");
    }
    // Inside a word it is as good as ever.
    assert!(e.suggest("সূ", "ryo", 7).iter().any(|s| s.text == "র্য"));
    assert_eq!(e.suggest("", "surjo", 1)[0].text, "সূর্য");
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
            e.convert_prose(&format!("{before}{typed}{before}"));
        }
    }
    // All sorts of neighbours, three at a time.
    let bits = [
        "a", "B", "7", ".", "@", "#", "/", ":", "\\", "-", "_", "'", "’", "`", "^", "ক", "্", "💥", " ", "\n", "D",
        "www.", "=", ")", "৫", "\u{20E3}", "no", "ta", "tar", "group", "+ve", "phone",
    ];
    for i in (0..bits.len().pow(3)).step_by(7) {
        let n = bits.len();
        e.convert_prose(&[bits[i % n], bits[i / n % n], bits[i / n / n]].concat());
    }
    let good = std::fs::read(MODEL).unwrap();
    assert!(Engine::new(b"").is_none());
    assert!(Engine::new(&good[..good.len() / 2]).is_none());
}
