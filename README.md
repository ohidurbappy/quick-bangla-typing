# Bangla Keyboard

Write Bangla the way you would text it: type `ami tomake bhalobashi`, get আমি তোমাকে ভালোবাসি.

**[Open the web app](https://ohidurbappy.github.io/bangla-keyboard/)** – installs as an app and works offline.

![The web app](docs/screenshot.png)

- **Suggestions that read the sentence.** Candidates are ranked by how people really spell Bangla in
  roman letters *and* by the words before the caret. After a number, `ta` is টা; elsewhere it is তা.
- **Casual spelling is fine.** `valo`, `bhalo` and `vlo` all find ভালো; `office` finds অফিস. For exact control
  there is a fixed scheme too, and its result is always in the list (`T` = ট, `N` = ণ, `^` = ঁ …).
- **It learns** the words you pick, on your device only.
- **Private.** No server, no analytics, no network use beyond loading the app itself.

## Typing

| Key | Does |
|---|---|
| Space | takes the highlighted word and adds a space |
| 1 – 7, click or tap | takes that word |
| ↑ ↓ | move the highlight |
| Tab | takes the word without a space |
| Enter | takes the word, then a new line (or sends the message) |
| Esc | keeps the roman letters, for English words |
| Backspace right after Space (web) | reopens the word |
| Ctrl + Space | switches between Bangla and English |

`.` types `।`, digits become Bangla digits, and `$` becomes `৳`.

## Windows

`BanglaKeyboard.exe`, from the [releases](https://github.com/ohidurbappy/bangla-keyboard/releases), brings the same
engine to every program. It is one portable file that lives in the
notification area: no installation, no administrator rights. Settings and learned words are in
`%APPDATA%\BanglaKeyboard`. Windows does not let it type into programs that run as administrator.

## Building

You need [Rust](https://rustup.rs) and nothing else; there are no JavaScript packages.

```sh
cargo test --workspace                       # everything
cargo build --release -p bangla-windows      # target/release/BanglaKeyboard.exe (on Windows)

rustup target add wasm32-unknown-unknown
cargo run -p xtask                           # web/bangla.wasm, and the version stamp in sw.js
python -m http.server                        # then open http://localhost:8000
```

Run `xtask` after changing anything the web app loads, and commit the result: GitHub Pages serves this
repository as it is, and the service worker refuses files that do not match their stamp.

To release, set `version` in `Cargo.toml`, run `cargo check` so that `Cargo.lock` follows, commit, and push a tag with
the same version: `git tag v1.2.0 && git push origin v1.2.0`. GitHub Actions tests, builds and publishes it.

| Path | |
|---|---|
| `crates/bangla-core` | the engine: plain Rust, no dependencies, no unsafe code |
| `crates/bangla-wasm` | its WebAssembly interface |
| `crates/bangla-windows` | the Windows program |
| `index.html`, `sw.js`, `web/` | the web app: plain JavaScript modules, no libraries |
| `model/bangla.model` | lexicon and statistics, built by [`tools/modelgen`](tools/modelgen/README.md) |

## How good is it?

Measured on words and sentences kept out of training, typed the way other people romanised them:

| | right word first | in the first three |
|---|---|---|
| Single words, no context | 75% | 91% |
| Words in running text | 89% | 97% |
| Previous engine, single words | 24% | 26% |

The previous engine expected Avro's exact spelling, which these typists did not use, so the comparison
says as much about casual typing as about the engines. Many remaining misses are variant spellings
such as আলি and আলী.

## Licence

The code is MIT. The model is derived from openly available corpora; see
[their sources and terms](tools/modelgen/README.md#data).
