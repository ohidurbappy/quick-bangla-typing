//! Builds and evaluates the engine's model file.
//!
//!   modelgen build <data dir> <model out>
//!   modelgen eval  <data dir> <model> [--show]
//!   modelgen type  <model> <file of roman phrases>
//!   modelgen try   <model> [text before] <roman>
//!
//! See README.md next to this crate for where the data comes from.

mod corpus;
mod eval;
mod spelling;

use std::path::Path;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args[..] {
        ["build", data, out] => {
            let model = corpus::build(Path::new(data));
            std::fs::write(out, &model).expect("write model");
            println!("wrote {out}: {:.2} MB", model.len() as f64 / 1e6);
        }
        ["eval", data, model] => eval::run(Path::new(data), model, false),
        ["eval", data, model, "--show"] => eval::run(Path::new(data), model, true),
        ["type", model, file] => eval::type_out(model, file),
        ["try", model, roman] => eval::show(model, "", roman),
        ["try", model, before, roman] => eval::show(model, before, roman),
        _ => {
            eprintln!("usage: modelgen build <data> <out> | eval <data> <model> [--show] | type <model> <file> | try <model> [before] <roman>");
            std::process::exit(2);
        }
    }
}

pub const THREADS: usize = 12;

/// Run `f` over the items on several threads, keeping order.
pub fn parallel<T: Sync, R: Send>(items: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let mut out: Vec<(usize, R)> = std::thread::scope(|s| {
        let workers: Vec<_> = (0..THREADS)
            .map(|_| {
                s.spawn(|| {
                    let mut mine = Vec::new();
                    loop {
                        let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        match items.get(i) {
                            Some(x) => mine.push((i, f(x))),
                            None => return mine,
                        }
                    }
                })
            })
            .collect();
        workers.into_iter().flat_map(|w| w.join().unwrap()).collect()
    });
    out.sort_by_key(|x| x.0);
    out.into_iter().map(|x| x.1).collect()
}
