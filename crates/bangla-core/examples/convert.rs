//! cargo run --release -p bangla-core --example convert

use bangla_core::Engine;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let model = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../model/bangla.model"))?;
    let mut bangla = Engine::new(&model).ok_or("unusable model")?;

    println!("{}", bangla.convert("ajke khub gorom poreche."));
    let words: Vec<String> = bangla.suggest("আমি তোমাকে ", "bhalobashi", 3).into_iter().map(|s| s.text).collect();
    println!("{}", words.join(", "));
    println!("{}", bangla.predict("আমি তোমাকে ", 3).join(", "));

    // The user prefers another spelling. Keep `export_user()` for the next time.
    bangla.learn("", "bhalobashi", "ভালবাসি");
    let learned = bangla.export_user();
    bangla.import_user(&learned);
    println!("{}", bangla.suggest("", "bhalobashi", 1)[0].text);
    Ok(())
}
