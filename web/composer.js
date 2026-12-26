// Turns a <textarea> into a phonetic editor.
//
// The word being typed simply sits in the textarea as roman letters. `words`
// remembers which stretches of the text are such letters (as opposed to English
// that was pasted, kept with Esc, or already there); it is carried along through
// every edit by comparing the text before and after. Because nothing depends on
// intercepting letter keys, soft keyboards, which report no usable key events,
// take the same path as hardware ones.

import { isWordChar } from './bangla.js';

const CHOICES = 7;
const PREDICTIONS = 5;
const TYPING = new Set(['insertText', 'insertCompositionText', 'insertFromComposition', 'insertLineBreak']);
const HUGS_WORD = /^[।॥,.?!;:)\]}…%]$/;

export class Composer {
  bangla = true;
  /** What to offer: null, a word in progress, or predictions (`next: true`). */
  view = null;

  #area;
  #engine;
  #hooks;
  #signal;
  #text = '';
  #words = [];
  #composing = false;
  #editing = false;
  /** The Space commit that Backspace can take back, while the caret is still behind it. */
  #last = null;
  /** A commit not yet taught to the engine: it may still be taken back. */
  #habit = null;
  /** Caret position right after a space nobody typed, or -1. */
  #freeSpace = -1;
  /** What was highlighted for the word in progress when the focus left it. */
  #left = null;
  /** Spellings committed since the text was loaded, to recognise them after an undo. */
  #spellings = new Set();

  /**
   * @param {HTMLTextAreaElement|HTMLInputElement} area
   * @param {import('./bangla.js').Bangla} engine may still be loading: call `engineReady` when it is done
   * @param {{changed(), show(view), learned(), learning(): boolean, predicting(): boolean, touch(): boolean}} hooks
   * @param {AbortSignal} [signal] lets go of the page when aborted
   */
  constructor(area, engine, hooks, signal) {
    this.#engine = engine;
    this.#hooks = hooks;
    this.#signal = signal;
    this.#attach(area);
    document.addEventListener('selectionchange', () => this.#onSelect(), { signal });
  }

  #attach(area) {
    this.#area = area;
    this.#text = area.value;
    const on = (type, listener) => area.addEventListener(type, listener, { signal: this.#signal });
    // Ahead of the page's own listeners, which may send the text off on Enter.
    area.addEventListener('keydown', e => this.#onKey(e), { capture: true, signal: this.#signal });
    on('beforeinput', e => this.#onBeforeInput(e));
    on('input', e => this.#onInput(e));
    on('compositionstart', () => { this.#composing = true; });
    on('compositionend', () => {
      this.#composing = false;
      if (this.#editing) return;
      this.#finishWaiting();
      this.refresh();
    });
    on('focus', () => this.refresh());
    on('blur', () => {
      const { view } = this;
      this.#left = view?.typed ? { word: view.word, text: this.#text, choice: view.items[view.active].text } : null;
      this.teach();
      this.#show(null);
    });
  }

  #focused() {
    return this.#area.getRootNode().activeElement === this.#area;
  }

  // ---- the text as a whole ----

  /** The textarea; a new one after every `load`. */
  get area() {
    return this.#area;
  }

  get state() {
    return { text: this.#area.value, caret: this.#area.selectionStart, words: this.#words };
  }

  load({ text, caret = text.length, words = [] }) {
    this.teach();
    this.#show(null);
    this.#renewArea();
    this.#area.value = text;
    this.#text = this.#area.value;
    this.#area.setSelectionRange(caret, caret);
    this.#words = words.filter(w => /^[A-Za-z^`]+$/.test(text.slice(w.start, w.end))).map(w => ({ ...w }));
    this.#last = null;
    this.#freeSpace = -1;
    this.#spellings.clear();
    this.#finishWaiting();
    this.refresh();
  }

  /** Setting `value` leaves the undo history, which would bring back pieces of another text. */
  #renewArea() {
    const old = this.#area;
    const focused = this.#focused();
    this.#attach(old.cloneNode());
    this.#composing = false;
    old.replaceWith(this.#area);
    if (focused) this.#area.focus();
  }

  /** Take over text changed in another tab without moving the caret's surroundings. */
  adopt(text, words = []) {
    const { at, removed, inserted } = difference(this.#text, text);
    const caret = this.#area.selectionStart;
    const moved = caret <= at ? caret : Math.max(at, caret + inserted.length - removed);
    this.load({ text, caret: moved, words });
  }

  engineReady() {
    this.#finishWaiting();
    this.refresh();
  }

  /** Write out the word under the caret, for when the text is about to leave the editor. */
  finish() {
    const word = this.#current();
    if (this.view?.typed) {
      this.#commit(this.view.items[this.view.active].text);
    } else if (word) {
      word.waiting = true;
      this.#finishWaiting();
    }
    this.#show(null);
  }

  /**
   * Put finished text in place of a range, as one step to undo. None of it is
   * taken for something being typed. Call `finish` before working out the range.
   */
  replace(start, end, text) {
    this.teach();
    this.#area.focus({ preventScroll: true }); // without the focus there would be no undo
    this.#edit(start, end, text);
    this.#show(null);
  }

  toggleLanguage() {
    if (this.view?.typed) this.#commit(this.view.items[this.view.active].text);
    this.bangla = !this.bangla;
    this.#show(null);
    this.refresh();
  }

  /** Learn the latest commit now that it has stood. */
  teach() {
    if (!this.#habit) return;
    const { before, typed, word } = this.#habit;
    this.#habit = null;
    if (!this.#hooks.learning()) return;
    this.#engine.learn(before, typed, word);
    this.#hooks.learned();
  }

  // ---- candidates ----

  /** Show what fits the word at the caret. Safe to call at any time. */
  refresh() {
    const word = this.#current();
    if (!word || !this.#engine.ready || !this.#focused()) {
      const stillNext = this.view?.next && this.view.at === this.#area.selectionStart && this.#collapsed();
      if (!stillNext) this.#show(null);
      return;
    }
    const before = this.#text.slice(0, word.start);
    const typed = this.#text.slice(word.start, word.end);
    const same = this.view?.typed === typed && this.view.word === word && this.view.before === before;
    // Rebuilding an unchanged list would swallow a click that is just being made.
    if (same) return;
    const items = this.#engine.suggest(before, typed, CHOICES);
    this.#show({ word, before, typed, items, active: this.#highlighted(word, items) });
    this.#left = null;
  }

  /** The item to begin with: the first, or the one highlighted before the focus went to a button. */
  #highlighted(word, items) {
    const left = this.#left;
    if (left?.word !== word || left.text !== this.#text) return 0;
    return Math.max(0, items.findIndex(item => item.text === left.choice));
  }

  /** Commit candidate `i`, by click or tap. */
  pick(i) {
    if (this.view?.next) {
      this.#commitNext(i);
    } else if (this.view) {
      // On a phone a tapped word is usually finished, and Space is far away.
      const spaced = this.#hooks.touch();
      this.#commit(this.view.items[i].text, spaced ? ' ' : '');
      if (spaced) this.#freeSpace = this.#area.selectionStart;
    }
  }

  /** Leave the roman letters as they are. */
  keep() {
    const kept = this.view?.word;
    this.#words = this.#words.filter(w => w !== kept);
    this.#show(null);
    this.#hooks.changed();
  }

  #show(view) {
    this.view = view;
    this.#hooks.show(view);
  }

  #collapsed() {
    return this.#area.selectionStart === this.#area.selectionEnd;
  }

  #current() {
    const caret = this.#area.selectionStart;
    if (!this.bangla || !this.#collapsed()) return undefined;
    return this.#words.find(w => w.start < caret && caret <= w.end);
  }

  #predict() {
    const at = this.#area.selectionStart;
    const lineIsDone = /^\s*(\n|$)/.test(this.#text.slice(at, at + 200));
    // The desktop popup would cover the text that follows; the touch strip has its own place.
    if (!this.#hooks.predicting() || !(lineIsDone || this.#hooks.touch())) return this.#show(null);
    const items = this.#engine.predict(this.#text.slice(0, at), PREDICTIONS).map(text => ({ text }));
    this.#show(items.length ? { next: true, at, items, active: -1 } : null);
  }

  // ---- changing the text ----

  /** Replace a range, as one step the user can undo. */
  #edit(start, end, insert) {
    this.#editing = true;
    const area = this.#area;
    if (!this.#focused() || !write(area, start, end, insert)) {
      area.setRangeText(insert, start, end, 'end');
      area.dispatchEvent(new InputEvent('input', { bubbles: true, inputType: 'insertText', data: insert }));
    }
    this.#editing = false;
    this.#text = area.value;
    this.#track({ at: start, removed: end - start, inserted: insert }, false);
    this.#last = null;
    this.#freeSpace = -1;
    this.#hooks.changed();
  }

  /** Write `word` for the word in progress, then `tail`. */
  #commit(word, tail = '') {
    const { word: range, before, typed } = this.view;
    const { start } = range;
    this.teach();
    this.#words = this.#words.filter(w => w !== range);
    this.#edit(start, range.end, word + tail);
    this.#afterCommit({ before, typed, word, start, tail });
  }

  #afterCommit({ before, typed, word, start, tail }) {
    this.#spellings.add(typed);
    this.#habit = { before, typed, word };
    if (tail === ' ') this.#last = { start, end: this.#area.selectionStart, typed, word };
    if (tail.trim() || tail === '\n') this.#show(null);
    else this.#predict();
  }

  #commitNext(i) {
    const word = this.view.items[i].text;
    const at = this.#area.selectionStart;
    const lead = /\S$/.test(this.#text.slice(0, at)) ? ' ' : '';
    const before = this.#text.slice(0, at) + lead;
    this.teach();
    this.#edit(at, at, `${lead}${word} `);
    this.#habit = { before, typed: '', word };
    this.#freeSpace = this.#area.selectionStart;
    this.#predict();
  }

  /** Turn the word just committed with Space back into its letters. */
  #reopen({ start, end, typed, word }) {
    this.#habit = null;
    this.#edit(start, end, typed);
    this.#words.push({ start, end: start + typed.length });
    this.refresh();
    if (this.view) {
      this.view.active = Math.max(0, this.view.items.findIndex(item => item.text === word));
      this.#show(this.view);
    }
  }

  /**
   * Commit words that were ended without us getting a say: while the engine was
   * still loading, or by a soft keyboard in the middle of its own composition.
   */
  #finishWaiting() {
    if (!this.#engine.ready || this.#composing) return;
    for (const range of this.#words.filter(w => w.waiting)) {
      const { start, end } = range;
      const { selectionStart, selectionEnd, selectionDirection } = this.#area;
      const before = this.#text.slice(0, start);
      const typed = this.#text.slice(start, end);
      const items = this.#engine.suggest(before, typed, CHOICES);
      const word = items[this.#highlighted(range, items)].text;
      const next = this.#text.slice(end, end + 1);
      const tail = next && this.#engine.punctuation(word.at(-1), next);
      this.teach();
      this.#words = this.#words.filter(w => w !== range);
      this.#edit(start, end + next.length, word + tail);
      if (selectionStart === selectionEnd && selectionEnd === end + next.length) {
        this.#afterCommit({ before, typed, word, start, tail });
      } else {
        this.#habit = { before, typed, word };
        const moved = at => (at <= start ? at : Math.max(start, at + word.length - typed.length));
        this.#area.setSelectionRange(moved(selectionStart), moved(selectionEnd), selectionDirection);
      }
    }
  }

  // ---- what the user does ----

  /** A character that is not part of a word. True if it has been dealt with. */
  #type(c) {
    if (!this.bangla) return false;
    const { view } = this;
    if (view?.typed) {
      const picked = /^[1-9]$/.test(c) && view.items[c - 1];
      if (picked) {
        this.#commit(picked.text);
      } else {
        const word = view.items[view.active].text;
        this.#commit(word, this.#engine.punctuation(word.at(-1), c));
      }
      return true;
    }
    if (/\s/.test(c) && view?.active >= 0) {
      this.#commitNext(view.active);
      return true;
    }
    const { selectionStart: start, selectionEnd: end } = this.#area;
    const afterFreeSpace = this.#collapsed() && start === this.#freeSpace;
    if (c === ' ' && afterFreeSpace) {
      this.#freeSpace = -1;
      return true;
    }
    if (c === '.' && start === end && this.#text[start - 1] === '।') {
      // Not the end of a sentence after all, but the start of "...".
      this.teach();
      this.#edit(start - 1, end, '..');
      this.#show(null);
      return true;
    }
    const hug = afterFreeSpace && HUGS_WORD.test(c) ? 1 : 0;
    const written = this.#engine.punctuation(this.#text[start - hug - 1] ?? '', c);
    const unfinished = this.#words.find(w => w.end === start);
    if (unfinished || (written === c && !hug)) return false;
    this.teach();
    this.#edit(start - hug, end, written);
    this.#show(null);
    return true;
  }

  #backspace() {
    const last = this.#last;
    if (!last || !this.#collapsed() || this.#area.selectionStart !== last.end) return false;
    this.#reopen(last);
    return true;
  }

  #move(step) {
    const { view } = this;
    if (view?.typed) {
      view.active = (view.active + step + view.items.length) % view.items.length;
    } else if (view?.next && (view.active >= 0 || (step > 0 && view.at === this.#text.length))) {
      view.active = Math.min(view.active + step, view.items.length - 1);
    } else {
      return false;
    }
    this.#show(view);
    return true;
  }

  /** Catch up if the page has set `value` itself, as when a message was sent. */
  #notice() {
    if (this.#composing || this.#area.value === this.#text) return;
    const change = difference(this.#text, this.#area.value);
    this.#text = this.#area.value;
    this.#track(change, false);
    this.#habit = this.#last = null;
    this.#freeSpace = -1;
    this.#show(null);
    this.refresh();
  }

  #onKey(e) {
    if (e.isComposing || e.keyCode === 229 || e.ctrlKey || e.metaKey || e.altKey) return;
    this.#notice();
    const { view } = this;
    const highlighted = view?.active >= 0;
    let done = false;
    if (e.key === 'ArrowDown') done = this.#move(1);
    else if (e.key === 'ArrowUp') done = this.#move(-1);
    else if (e.key === 'ArrowRight') done = Boolean(view?.next && highlighted && this.#move(1));
    else if (e.key === 'ArrowLeft') done = Boolean(view?.next && highlighted && this.#move(-1));
    else if (e.key === 'Backspace') done = this.#backspace();
    else if (e.key === 'Escape' && view) {
      this.keep();
      done = true;
    } else if (e.key === 'Enter' && view?.typed) {
      // The key itself then adds the line, or sends the message.
      this.#commit(view.items[view.active].text);
      this.#show(null);
    } else if ((e.key === 'Enter' || (e.key === 'Tab' && !e.shiftKey)) && highlighted) {
      if (view.next) this.#commitNext(view.active);
      else this.#commit(view.items[view.active].text);
      done = true;
    } else if (e.key === 'Delete' && e.shiftKey && highlighted && view.typed) {
      this.#engine.forget(view.items[view.active].text);
      this.#hooks.learned();
      this.view = null;
      this.refresh();
      done = true;
    } else if (e.key.length === 1 && !isWordChar(e.key)) {
      done = this.#type(e.key);
    }
    if (done) {
      e.preventDefault();
      e.stopImmediatePropagation();
    }
  }

  /** The same for keyboards whose keydown does not say what was pressed. */
  #onBeforeInput(e) {
    if (e.isComposing || !e.cancelable || this.#editing) return;
    this.#notice();
    let done = false;
    if (e.inputType === 'insertText' && e.data?.length === 1 && !isWordChar(e.data)) done = this.#type(e.data);
    else if (e.inputType === 'insertLineBreak' && this.view?.active >= 0) done = this.#type('\n');
    else if (e.inputType === 'deleteContentBackward') done = this.#backspace();
    if (done) e.preventDefault();
  }

  #onInput(e) {
    // Input methods also report input that `beforeinput` has already replaced.
    if (this.#editing || this.#area.value === this.#text) return;
    const last = this.#last;
    this.#last = null;
    this.#freeSpace = -1;
    const undoing = e.inputType.startsWith('history');
    const change = difference(this.#text, this.#area.value, undoing ? undefined : this.#area.selectionEnd);
    this.#text = this.#area.value;

    const typing = this.bangla && TYPING.has(e.inputType);
    this.#track(change, typing);

    if (last && e.inputType === 'deleteContentBackward' && change.removed === 1 && change.at === last.end - 1) {
      this.#reopen({ ...last, end: last.end - 1 });
      return;
    }
    if (undoing) {
      this.#habit = null;
      if (this.#spellings.has(change.inserted)) this.#resume(change);
    } else {
      this.teach();
      if (typing && !this.#composing) this.#mapStray(change);
      this.#finishWaiting();
    }
    this.#hooks.changed();
    this.refresh();
  }

  /** Undo brought back the letters of a word: carry on with it. */
  #resume({ at, inserted }) {
    const end = at + inserted.length;
    this.#words.push({ start: at, end });
    this.#area.setSelectionRange(end, end);
  }

  /** Punctuation that got past `beforeinput`, such as iOS's double-space full stop. */
  #mapStray({ at, inserted }) {
    if (inserted.length > 2 || /[A-Za-z^`\n]/.test(inserted) || this.#words.some(w => w.end === at)) return;
    let written = '';
    for (const c of inserted) written += this.#engine.punctuation(written.at(-1) ?? this.#text[at - 1] ?? '', c);
    if (written !== inserted) this.#edit(at, at + inserted.length, written);
  }

  #onSelect() {
    if (this.#editing || !this.#focused()) return;
    const caret = this.#area.selectionEnd;
    if (this.#last && caret !== this.#last.end) this.#last = null;
    if (caret !== this.#freeSpace) this.#freeSpace = -1;
    // Before `input` has been handled the text is not the one we know.
    if (this.#area.value === this.#text) this.refresh();
  }

  // ---- bookkeeping ----

  /** Carry `words` over a change; letters typed next to or into one extend it. */
  #track({ at, removed, inserted }, typing) {
    if (!removed && !inserted) return;
    const end = at + removed;
    const delta = inserted.length - removed;
    const letters = typing ? inserted.match(/^[A-Za-z^`]*/)[0].length : 0;
    const rest = inserted.length - letters;
    const joins = letters > 0 && !rest;
    const kept = [];
    let host = joins ? { start: at, end: at + letters } : null;

    for (const w of this.#words) {
      if (w.end < at || (w.end === at && !letters)) {
        kept.push(w);
        if (typing && rest && w.end === at) w.waiting = true;
      } else if (w.start > end || (w.start === end && !joins)) {
        w.start += delta;
        w.end += delta;
        kept.push(w);
      } else if (joins || !inserted) {
        // Typed into, or partly deleted. Object identity marks "the same word".
        const stop = w.end <= end ? at + inserted.length : w.end + delta;
        w.start = Math.min(w.start, at);
        w.end = Math.max(stop, host?.end ?? 0);
        delete w.waiting;
        if (host) kept.splice(0, kept.length, ...kept.filter(k => k !== host));
        host = w;
        if (w.end > w.start) kept.push(w);
      } else if (letters && w.end === at) {
        w.end += letters;
        w.waiting = true;
        kept.push(w);
      }
      // Anything else put into the middle of a word ends its story.
    }

    if (joins && !kept.includes(host)) {
      if (!isWordChar(this.#text[at - 1] ?? ' ')) kept.push(host); // else it extends English
    } else if (letters && rest && !kept.some(w => w.end === at + letters) && !isWordChar(this.#text[at - 1] ?? ' ')) {
      kept.push({ start: at, end: at + letters, waiting: true });
    }
    this.#words = kept;
  }
}

/**
 * Put text in place of a range of `area`, which must have the focus, as one step
 * the user can undo. False if the browser cannot do that.
 */
export function write(area, start, end, text) {
  const { value } = area;
  // Browsers only cut between whole characters: asked for the য় of হয়ে, they take the ে as well.
  let from = start;
  let to = end;
  while (hangsOn(value[to - 1], value[to])) to++;
  while (from && (hangsOn(value[from - 1], value[from]) || hangsOn(value[from - 1], value[to]))) from--;
  let whole = value.slice(from, start) + text + value.slice(end, to);
  // Chromium's redo loses lines if the empty last one was replaced with them. That remains where only
  // the old text ends with an empty line, as when Word text is pasted over all of it: undo is right, also
  // after a redo, but the redo brings back the first of the new lines at most. Taking the line break
  // out by itself would avoid it, but then there would be two steps to undo.
  if (from < to && to === value.length && value.endsWith('\n') && whole.endsWith('\n')) {
    to--;
    whole = whole.slice(0, -1);
  }
  area.setSelectionRange(from, to);
  const done = whole
    ? (whole.includes('\n') && writeLines(area, whole)) || document.execCommand('insertText', false, whole)
    : from === to || document.execCommand('delete');
  if (!done) return false;
  const caret = start + text.length;
  if (area.selectionStart !== caret) area.setSelectionRange(caret, caret);
  return true;
}

/** With insertText, Chromium's time grows with the square of the lines: half a minute for 6000. */
function writeLines(area, text) {
  const { value, selectionStart, selectionEnd } = area;
  const html = text.replaceAll('&', '&amp;').replaceAll('<', '&lt;');
  if (!document.execCommand('insertHTML', false, html)) return false;
  if (area.value === value.slice(0, selectionStart) + text + value.slice(selectionEnd)) return true;
  document.execCommand('undo'); // a browser that takes it for more than text
  return false;
}

/** Whether two neighbours in a text are, or are part of, one character to the reader. */
function hangsOn(before = ' ', after = ' ') {
  return /[\p{M}\u200c\u200d\udc00-\udfff]/u.test(after) || (/[\u09cd\u200d]/.test(before) && /\S/.test(after));
}

/** The one stretch in which two texts differ. `caret`, if known, is its likely end in `now`. */
export function difference(old, now, caret) {
  let tail = now.length - caret;
  if (caret === undefined || !old.endsWith(now.slice(caret))) {
    tail = 0;
    const most = Math.min(old.length, now.length);
    while (tail < most && old.at(-1 - tail) === now.at(-1 - tail)) tail++;
  }
  const most = Math.min(old.length, now.length) - tail;
  let at = 0;
  while (at < most && old[at] === now[at]) at++;
  return { at, removed: old.length - tail - at, inserted: now.slice(at, now.length - tail) };
}
