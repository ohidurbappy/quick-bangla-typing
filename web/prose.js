// Converts long texts bit by bit, so that the page can be used and the user can
// change their mind meanwhile. The engine needs about a millisecond for every
// different word.

/** A piece has at least this many characters. It is work for about a tenth of a second. */
const PIECE = 1500;
/** Milliseconds of work before the page gets its turn. */
const WORK = 40;

const SENTENCE_END = /([A-Za-z]*)([.!?\u0964\u0965])["'”’)\]]*\s+/g;
/** What follows tells how to read S. Alam, Tk. 500 and road no. 5. */
const ABBREVIATION = /^(?:[a-z]|tk|no)$/i;

/** Where the first sentence that ends in `text` ends, or 0. */
function sentenceEnd(text) {
  for (const { 0: { length }, 1: word, 2: mark, index } of text.matchAll(SENTENCE_END)) {
    if (mark !== '.' || !ABBREVIATION.test(word)) return index + length;
  }
  return 0;
}

/**
 * Cut a text into pieces that add up to it: after a line if there is an end near
 * enough, or else after a sentence. Where nobody has put a full stop for very
 * long, a space has to do.
 */
export function* pieces(text) {
  let from = 0;
  while (text.length - from > PIECE * 1.5) {
    const wanted = from + PIECE;
    const longest = wanted + PIECE;
    let to = text.indexOf('\n', wanted) + 1 || text.length;
    if (to > longest) {
      const end = sentenceEnd(text.slice(wanted, longest));
      if (end) to = wanted + end;
    }
    if (to > longest) {
      const last = text.lastIndexOf(' ', longest);
      const space = last > from ? last : text.indexOf(' ', longest);
      to = Math.min(to, space + 1 || to);
    }
    yield text.slice(from, to);
    from = to;
  }
  if (from < text.length) yield text.slice(from);
}

/**
 * @param {string} text
 * @param {(piece: string) => {text: string, changed: boolean}} convert
 * @param {{signal: AbortSignal, onLine(from: string, to: string), onPause(part: number)}} options
 * @returns {Promise<{text: string, caret(at: number): number}|null>} null if it was stopped;
 *   `caret` tells where a place in the old text is in the new one
 */
export async function convertInPieces(text, convert, { signal, onLine, onPause }) {
  const done = []; // the pieces, and where they are in both texts
  const lines = new Lines(onLine);
  let result = '';
  let changed = false;
  let at = 0;
  let since = -Infinity; // the first turn is for showing that something is going on
  for (const piece of pieces(text)) {
    if (performance.now() - since > WORK) {
      onPause(at / text.length);
      await nextTurn();
      since = performance.now();
    }
    if (signal.aborted) return null;
    const { text: converted, changed: any } = convert(piece);
    changed ||= any;
    done.push({ piece, at, to: result.length, length: converted.length });
    lines.add(piece, converted);
    result += converted;
    at += piece.length;
  }
  lines.end();
  onPause(1);

  const caret = place => {
    const last = done.findLast(({ at }) => at < place);
    if (!last) return 0;
    const inside = place - last.at;
    if (inside >= last.piece.length) return last.to + last.length;
    let before = last.piece.slice(0, inside);
    if (/[A-Za-z]$/.test(before)) before += last.piece.slice(inside).match(/^[A-Za-z]*/)[0]; // to the end of the word
    return last.to + Math.min(convert(before).text.length, last.length);
  };
  return changed ? { text: result, caret } : { text, caret: place => place };
}

/** Puts pieces together again to lines. */
class Lines {
  #onLine;
  #from = '';
  #to = '';

  constructor(onLine) {
    this.#onLine = onLine;
  }

  add(from, to) {
    this.#from += from;
    this.#to += to;
    if (!from.endsWith('\n')) return;
    this.#from = this.#from.slice(0, -1);
    this.#to = this.#to.slice(0, -1);
    this.end();
  }

  end() {
    const from = this.#from.split('\n');
    const to = this.#to.split('\n');
    if (from.length === to.length) from.forEach((line, i) => this.#onLine(line, to[i]));
    else this.#onLine(this.#from, this.#to);
    this.#from = this.#to = '';
  }
}

/** Not a timer, which would nearly stand still in a tab in the background. */
function nextTurn() {
  return new Promise(resolve => {
    const { port1, port2 } = new MessageChannel();
    port1.onmessage = () => {
      port1.close();
      resolve();
    };
    port2.postMessage(null);
  });
}
