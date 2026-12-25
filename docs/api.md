# API guide

The engine turns roman letters into Bangla and suggests words, on the user's own device. Pick your way in:

| You want | Use |
|---|---|
| Bangla typing in a text field of your website | [`attach`](#a-text-field-on-your-website) |
| to convert text or build your own interface in JavaScript | [`Bangla`](#the-engine-in-javascript) |
| Python, C, C++, C#, Go, Java, … | [the C library](#other-programming-languages) |
| Rust | [the crate](#rust) |

All of them share the same few ideas, so read [how to use it well](#how-to-use-it-well) if you build an interface.

## A text field on your website

```html
<textarea id="message"></textarea>

<script type="module">
  import { attach } from 'https://ohidurbappy.github.io/bangla-keyboard/web/attach.js';
  attach(document.getElementById('message'));
</script>
```

The user types `ami`, a list opens at the caret, and Space writes আমি. The keys are those in the
[README](../README.md#typing). See it [live](https://ohidurbappy.github.io/bangla-keyboard/examples/web/)
([source](../examples/web/index.html)).

It works with `<textarea>` and with `<input>` of type `text` and `search`. Rich text editors (`contenteditable`) are
not supported. The first use downloads about 6 MB (4.5 MB compressed), and until that is done letters stay as typed.

### Options

`attach(field, options)` takes:

| Option | Default | |
|---|---|---|
| `enabled` | `true` | `false` starts in English |
| `shortcut` | `true` | Ctrl + Space switches between Bangla and English |
| `learning` | `true` | learn from what the user picks |
| `predictions` | `true` | suggest the next word after a space |
| `onToggle(enabled)` | | the language changed, so your button can follow |
| `onLearn()` | | there is something new to [store](#remembering-what-was-learned) |
| `engine` | shared | a `Bangla` of your own; otherwise all fields on the page share one |
| `labels` | English | `{ candidates, next, keep, completion }`, for tooltips and screen readers |

It returns an object with

- `enabled`: read it, or set it to switch the language;
- `toggle()`: the same as the shortcut;
- `finish()`: write out the word in progress. This happens by itself on Enter and when the field loses focus. Call it if
  you read the text at another moment, such as on Ctrl + Enter;
- `ready`: a promise that settles when suggestions work, and rejects if the download failed. `engine.load()` tries again;
- `engine`: the `Bangla` behind it;
- `detach()`: remove everything again. Call it when your component goes away.

Text changes made by the keyboard arrive as normal `input` events, so frameworks notice them. In React:

```jsx
useEffect(() => {
  const keyboard = attach(ref.current);
  return () => keyboard.detach();
}, []);
```

### Colours

The list follows the `color-scheme` of the field. To change its looks, set any of these custom properties on the page:

```css
:root {
  --bangla-accent: #0b6b52;     /* the highlighted word */
  --bangla-highlight: #e1eee9;  /* and what is behind it */
  --bangla-surface: #fff;
  --bangla-ink: #1f1d1a;
  --bangla-quiet: #67625a;      /* numbers and longer words */
  --bangla-line: #e2ded5;
  --bangla-font: "Noto Sans Bengali", sans-serif;
}
```

## The engine in JavaScript

```js
import { Bangla } from 'https://ohidurbappy.github.io/bangla-keyboard/web/bangla.js';

const bangla = await Bangla.load();
bangla.convert('ami tomake bhalobashi.');            // 'আমি তোমাকে ভালোবাসি।'
bangla.suggest('আমি তোমাকে ', 'bhalobashi', 3);      // [{ text: 'ভালোবাসি', kind: 'match' }, …]
bangla.predict('আমি তোমাকে ', 3);                    // likely next words
```

| Method | |
|---|---|
| `Bangla.load(options)` | an engine that is ready for use |
| `new Bangla()`, then `load(options)` | the same in two steps; `ready` tells whether it worked, and `load` may be called again |
| `convert(text)` | whole text, the best word every time |
| `suggest(before, typed, max = 7)` | candidates for one word, best first |
| `predict(before, max = 5)` | likely next words |
| `learn(before, typed, word)`, `forget(word)` | see [learning](#remembering-what-was-learned) |
| `exportLearned()`, `importLearned(text)` | |
| `transliterate(typed)` | one word by the fixed scheme, without dictionary |
| `punctuation(previous, c)` | what a digit or punctuation key writes: `.` is `।`, `1` is `১` |

`load` takes `onProgress(part)`, called with 0 to 1 while the model arrives, and `wasm` and `model`: another address for
these two files, or their content as a `Uint8Array`.

### Node, Deno, Bun and bundlers

```sh
npm install github:ohidurbappy/bangla-keyboard
```

```js
import { Bangla } from 'bangla-keyboard';
import { attach } from 'bangla-keyboard/attach';
```

Node needs version 22.3 or later ([example](../examples/node/example.mjs)). Vite finds the two data files by itself when
it builds. If another bundler does not, give `load` their addresses; the package exports them as
`bangla-keyboard/bangla.wasm` and `bangla-keyboard/bangla.model`.

### Hosting it yourself

The address above always serves the newest version, which may change under you. For a site that matters, take
`bangla-keyboard-web.zip` from a [release](https://github.com/ohidurbappy/bangla-keyboard/releases) and serve its `web`
and `model` folders side by side.

If your site has a Content Security Policy, it must allow, for wherever the files are:

```
script-src https://ohidurbappy.github.io 'wasm-unsafe-eval'; connect-src https://ohidurbappy.github.io
```

`attach` needs a browser from 2024 or later (Chrome and Edge 123, Firefox 125, Safari 17.5).

## Other programming languages

Every release has `bangla-library.zip`: the C header, and one self-contained library for each of Windows (x64), Linux
(x64 and ARM64) and macOS (Intel and Apple). For another system, build it with Rust:
`cargo build --release -p bangla-ffi`.

Each example is one file with a small wrapper that you can copy into your project, and a demonstration at its end:

| | Needs |
|---|---|
| [Python](../examples/python/bangla.py) | Python 3, nothing else |
| [C](../examples/c/example.c) | any C compiler; the header works in C++ too |
| [C#](../examples/csharp/Bangla.cs) | .NET 10 to run the file as it is; the class works from .NET Core 3 |
| [Go](../examples/go/example.go) | cgo |
| [Java](../examples/java/Bangla.java) | Java 22 |

In Python, for one:

```python
from bangla import Bangla

bangla = Bangla("library/linux-x64/libbangla.so")
bangla.convert("ami tomake bhalobashi.")          # 'আমি তোমাকে ভালোবাসি।'
bangla.suggest("আমি তোমাকে ", "bhalobashi", 3)    # [('ভালোবাসি', 'match'), …]
```

### The C interface

[`bangla.h`](../crates/bangla-ffi/include/bangla.h) is the reference. For a language without an example:

- `bangla_new` starts an engine. It takes about 30 MB of memory; make one and keep it. `bangla_free` ends it.
- Text goes in and comes out as UTF-8 ending in a zero byte.
- Release every string you get with `bangla_string_free`, never with your language's own `free`. Declare the result as
  a plain pointer and copy the text out first: many languages offer to convert it for you and then lose the pointer.
- Lists are lines of text. Each line of `bangla_suggest` begins with one byte for the kind: `m`, `c` or `l`.
- An engine may be used from several threads at once.

### Rust

```toml
[dependencies]
bangla-core = { git = "https://github.com/ohidurbappy/bangla-keyboard" }
```

```rust
let bangla = bangla_core::Engine::new(&std::fs::read("bangla.model")?).ok_or("unusable model")?;
bangla.convert("ami tomake bhalobashi.");
```

The model is [`model/bangla.model`](../model/bangla.model); `include_bytes!` works as well. Here is a
[longer example](../crates/bangla-core/examples/convert.rs).

## How to use it well

**Give the text before the word.** `before` is what stands to the left of the word, in Bangla. It decides close calls:
after a number `ta` is টা, elsewhere it is তা. A few words are enough, and the engine looks no further back.

**The first suggestion is the answer.** It is what Space should write, and what `convert` takes. The kinds are

- `match`: a word for what was typed;
- `completion`: a longer word that begins like it. Never the first, so Space cannot surprise anyone;
- `literal`: spelled exactly as the fixed scheme says, for names and rare words. A list of two or more always has it.

**A roman word** is made of the letters `A`–`Z`, `a`–`z`, `^` (ঁ) and `` ` ``. Everything else ends it. `convert`
does this for you, leaves Bangla as it is, and turns English words into Bangla too, since it cannot tell them apart.

### Remembering what was learned

Call `learn` when the user has settled on a word, with an empty `typed` if they picked a predicted one. From then on it
ranks higher. The engine keeps this in memory only, so store it yourself:

```js
const engine = await Bangla.load();
engine.importLearned(localStorage.getItem('bangla') ?? '');
attach(field, { engine, onLearn: () => localStorage.setItem('bangla', engine.exportLearned()) });
```

The text holds words the user has written. Treat it as private, and on a server keep one engine for each user.

## Versions

Releases follow [semantic versioning](https://semver.org) for what this page describes. Which words are suggested, and
in what order, is not part of that: it changes whenever the model gets better.
