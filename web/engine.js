// The Rust engine, as plain functions on strings.
// See crates/bangla-wasm/src/lib.rs for the other side of this interface.

const encoder = new TextEncoder();
const decoder = new TextDecoder();

/** Only this much of the text to the left can matter to the engine. */
const CONTEXT = 300;

const KINDS = { m: 'match', c: 'completion', l: 'literal' };

export const isWordChar = c => /^[A-Za-z^`]$/.test(c);

let wasm = null;

export const engine = {
  /** True once suggestions work. Punctuation works a little earlier. */
  ready: false,

  /** Fetch and start everything; may be called again after a failure. */
  async load(onProgress) {
    const model = fetchBytes('../model/bangla.model', onProgress);
    model.catch(() => {}); // reported below, after the code has had its turn
    if (!wasm) {
      const { instance } = await WebAssembly.instantiate(await fetchBytes('bangla.wasm'));
      wasm = instance.exports;
    }
    if (!wasm.load(...pass(await model))) throw new Error('unusable model');
    engine.ready = true;
  },

  suggest(before, typed, max) {
    const lines = take(wasm.suggest(...pass(before.slice(-CONTEXT)), ...pass(typed), max));
    return lines.split('\n').map(line => ({ kind: KINDS[line[0]], text: line.slice(1) }));
  },

  predict(before, max) {
    return take(wasm.predict(...pass(before.slice(-CONTEXT)), max)).split('\n').filter(Boolean);
  },

  learn(before, typed, word) {
    wasm.learn(...pass(before.slice(-CONTEXT)), ...pass(typed), ...pass(word));
  },

  forget(word) {
    wasm.forget(...pass(word));
  },

  /** What the key `c` writes after `previous` (one character, or ''). */
  punctuation(previous, c) {
    if (!wasm) return c;
    return String.fromCodePoint(wasm.punctuation(previous ? previous.codePointAt(0) : 0, c.codePointAt(0)));
  },

  exportLearned: () => take(wasm.export_user()),
  importLearned: data => wasm.import_user(...pass(data)),
};

function pass(data) {
  const bytes = typeof data === 'string' ? encoder.encode(data) : data;
  const at = wasm.alloc(bytes.length);
  new Uint8Array(wasm.memory.buffer, at, bytes.length).set(bytes);
  return [at, bytes.length];
}

function take(length) {
  return decoder.decode(new Uint8Array(wasm.memory.buffer, wasm.result(), length));
}

async function fetchBytes(path, onProgress) {
  const response = await fetch(new URL(path, import.meta.url));
  if (!response.ok) throw new Error(`${path}: ${response.status}`);
  // With compression in transit the length says nothing about our progress.
  const total = response.headers.has('Content-Encoding') ? 0 : Number(response.headers.get('Content-Length'));
  if (!onProgress || !total) return new Uint8Array(await response.arrayBuffer());

  const bytes = new Uint8Array(total);
  let filled = 0;
  for (const reader = response.body.getReader(); ;) {
    const { done, value } = await reader.read();
    if (done) break;
    bytes.set(value, filled);
    filled += value.length;
    onProgress(filled / total);
  }
  if (filled !== total) throw new Error(`${path}: cut short`);
  return bytes;
}
