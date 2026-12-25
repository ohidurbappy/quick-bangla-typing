// The Bangla engine for JavaScript: browsers, workers, Node, Deno and Bun.
// Guide: docs/api.md. The other side of this interface is crates/bangla-wasm.
//
//   import { Bangla } from 'https://ohidurbappy.github.io/bangla-keyboard/web/bangla.js';
//   const bangla = await Bangla.load();
//   bangla.convert('ami tomake bhalobashi'); // আমি তোমাকে ভালোবাসি

const encoder = new TextEncoder();
const decoder = new TextDecoder();

/** Only this much of the text to the left can matter to the engine. */
const CONTEXT = 300;

const KINDS = { m: 'match', c: 'completion', l: 'literal' };

/** Whether a character is part of a roman word, rather than ending it. */
export const isWordChar = c => /^[A-Za-z^`]$/.test(c);

/**
 * @typedef {object} Suggestion
 * @property {string} text
 * @property {'match'|'completion'|'literal'} kind matches what was typed, starts
 *   with it, or is spelled exactly as the fixed scheme says
 */

export class Bangla {
  /** True once suggestions work. Punctuation works a little earlier. */
  ready = false;

  #wasm = null;
  #loading = null;

  /** An engine that is ready for use. For the options see the other `load`. */
  static async load(options) {
    const bangla = new Bangla();
    await bangla.load(options);
    return bangla;
  }

  /**
   * Fetch and start everything (about 6 MB). Calling it again joins the attempt
   * under way, does nothing once it has worked, and retries after a failure.
   *
   * @param {object} [options]
   * @param {(part: number) => void} [options.onProgress] called with 0 to 1, if the size is known
   * @param {string|URL|Uint8Array} [options.wasm] another place for bangla.wasm, or its content
   * @param {string|URL|Uint8Array} [options.model] the same for bangla.model
   */
  async load(options) {
    if (this.ready) return;
    this.#loading ??= this.#start(options).finally(() => { this.#loading = null; });
    await this.#loading;
  }

  async #start({
    onProgress,
    wasm = new URL('./bangla.wasm', import.meta.url),
    model = new URL('../model/bangla.model', import.meta.url),
  } = {}) {
    const data = bytesOf(model, onProgress);
    data.catch(() => {}); // reported below, after the code has had its turn
    if (!this.#wasm) {
      const { instance } = await WebAssembly.instantiate(await bytesOf(wasm));
      this.#wasm = instance.exports;
    }
    if (!this.#wasm.load(...this.#pass(await data))) throw new Error('unusable model');
    this.ready = true;
  }

  /** Whole text at once, taking the best word every time. */
  convert(text) {
    return this.#take(this.#wasm.convert(...this.#pass(text)));
  }

  /**
   * Candidates for one roman word, best first.
   *
   * @param {string} before the text to the left of the word, which decides close calls
   * @param {string} typed
   * @returns {Suggestion[]} the first is what Space should write, and never a completion
   */
  suggest(before, typed, max = 7) {
    const lines = this.#take(this.#wasm.suggest(...this.#context(before), ...this.#pass(typed), max));
    return lines.split('\n').filter(Boolean).map(line => ({ kind: KINDS[line[0]], text: line.slice(1) }));
  }

  /** Likely next words, before anything is typed. @returns {string[]} */
  predict(before, max = 5) {
    return this.#take(this.#wasm.predict(...this.#context(before), max)).split('\n').filter(Boolean);
  }

  /** Remember that `word` was chosen for `typed` (may be empty) after `before`. */
  learn(before, typed, word) {
    this.#wasm.learn(...this.#context(before), ...this.#pass(typed), ...this.#pass(word));
  }

  /** Forget a learned word. */
  forget(word) {
    this.#wasm.forget(...this.#pass(word));
  }

  /** What has been learned, as text to store. */
  exportLearned() {
    return this.#take(this.#wasm.export_user());
  }

  /** Replace what has been learned; an empty string clears it. */
  importLearned(data) {
    this.#wasm.import_user(...this.#pass(data));
  }

  /** One word by the fixed scheme alone, without dictionary or context. */
  transliterate(typed) {
    return this.#take(this.#wasm.transliterate(...this.#pass(typed)));
  }

  /** What the key `c` writes after `previous` (one character, or ''). */
  punctuation(previous, c) {
    if (!this.#wasm) return c;
    return String.fromCodePoint(this.#wasm.punctuation(previous ? previous.codePointAt(0) : 0, c.codePointAt(0)));
  }

  #context(before) {
    return this.#pass(before.slice(-CONTEXT));
  }

  #pass(data) {
    const bytes = typeof data === 'string' ? encoder.encode(data) : data;
    const at = this.#wasm.alloc(bytes.length);
    new Uint8Array(this.#wasm.memory.buffer, at, bytes.length).set(bytes);
    return [at, bytes.length];
  }

  #take(length) {
    return decoder.decode(new Uint8Array(this.#wasm.memory.buffer, this.#wasm.result(), length));
  }
}

async function bytesOf(source, onProgress) {
  if (source instanceof Uint8Array) return source;
  const url = new URL(source, import.meta.url);
  // Outside a browser the files are on disk, which `fetch` does not read.
  if (url.protocol === 'file:') return globalThis.process.getBuiltinModule('node:fs').readFileSync(url);

  const response = await fetch(url);
  if (!response.ok) throw new Error(`${url}: ${response.status}`);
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
  if (filled !== total) throw new Error(`${url}: cut short`);
  return bytes;
}
