// The Bijoy converter on the tools page.

import { difference, write } from './composer.js';
import { t } from './i18n.js';
import { copyText, toast } from './ui.js';
import { readBijoy, withFont } from './word-html.js';

const byId = id => document.getElementById(id);

const FONT = 'SutonnyMJ';
/** From this length on, wait for a pause in the typing. */
const LONG = 20_000;
/** The same as `has_bangla` in bijoy.rs. */
const BANGLA = /[\u0980-\u09f1]/g;
/** How many characters of earlier texts to remember for undo. */
const MEMORY = 10_000_000;

/**
 * @param {import('./bangla.js').Bangla} engine
 * @param {() => boolean} loaded whether the engine can be used yet
 * @returns {() => void} brings everything up to date
 */
export function setUpBijoy(engine, loaded) {
  const input = byId('bijoy-input');
  const output = byId('bijoy-output');
  const toBijoy = () => byId('to-bijoy').checked;
  const older = () => byId('fonts-older').checked;

  /** The text of `input` as far as it has been dealt with. */
  let text = '';
  /** What in it is not Bijoy, going by the fonts of a paste, or as the user says. */
  let kept = [];
  let keeping = true;
  /** `kept` for the texts so far, because undo and redo bring back only the text. */
  const known = new Map();
  /** Whether a change of `input` is our own. */
  let writing = false;
  /** The result in stretches. Those that are `foreign` have been left alone. */
  let parts = [];
  let timer = null;

  function convertSoon() {
    clearTimeout(timer);
    if (input.value.length < LONG) convert();
    else timer = setTimeout(convert, 250);
  }

  function convert() {
    clearTimeout(timer);
    if (!loaded()) return;
    const repaired = repair(text);
    const source = repaired?.text ?? text;
    const unknown = new Set();
    const by = convertOne => ({ text: from, foreign }) => {
      if (foreign) return { text: from, foreign };
      const result = convertOne(from);
      for (const c of result.unknown) unknown.add(c);
      return { text: result.text, foreign };
    };
    // Without any Bangla it may be Bijoy already, where quotation marks and dashes are parts of letters.
    if (toBijoy() && source.search(BANGLA) < 0) parts = split(source, [{ start: 0, end: source.length }]);
    else if (toBijoy()) parts = apartFromLatin(source).map(by(from => engine.unicodeToBijoy(from, older())));
    else if (repaired) parts = [{ text: source, foreign: true }];
    else parts = split(source, keeping ? kept : []).map(by(from => engine.bijoyToUnicode(from)));
    output.value = parts.map(part => part.text).join('');
    showNotes(repaired, unknown);
  }

  function showNotes(repaired, unknown) {
    const note = (name, message, action) => {
      byId(`note-${name}`).hidden = !message;
      const place = byId(`note-${name}`).firstElementChild;
      // Only on a change, because screen readers read it out.
      if (message && place.textContent !== message) place.textContent = message;
      const button = byId(`note-${name}`).querySelector('button');
      if (!button) return;
      button.hidden = !action;
      button.textContent = action ?? '';
    };
    const outside = toBijoy() ? text : split(text, kept).filter(part => !part.foreign).map(part => part.text).join('');
    const bangla = outside.match(BANGLA)?.length ?? 0;
    const others = outside.replace(BANGLA, '').replace(/[\s\p{P}\p{Cf}]/gu, '').length;

    if (repaired) note('kind', t(repaired.whole ? 'garbled' : 'garbledLost'));
    else if (toBijoy()) note('kind', text.trim() && !bangla ? t('noUnicode') : '', t('makeUnicode'));
    else if (bangla > others && output.value === text) note('kind', t('alreadyUnicode'), t('makeBijoy'));
    else note('kind', bangla ? t('partlyUnicode') : '');

    const list = kept.map(({ start, end }) => text.slice(start, end).trim()).filter(Boolean);
    if (toBijoy() || repaired || !list.length) note('kept', '');
    else if (keeping) note('kept', t('kept', { list: brief(list) }), t('convertKept'));
    else note('kept', t('keptConverted'), t('keepAgain'));

    note('unknown', unknown.size ? t('unknown', { list: [...unknown].slice(0, 40).map(nameOf).join('  ') }) : '');
  }

  function remember() {
    if (!kept.length && !known.size) return;
    known.delete(text); // which makes it the latest
    known.set(text, kept);
    while (known.size > 1 && known.size > MEMORY / (text.length + 1000)) known.delete(known.keys().next().value);
  }

  /** Follow the text of `input` with `kept`. */
  function follow(undoing) {
    if (input.value === text) return;
    const earlier = undoing && known.get(input.value);
    kept = earlier || shift(kept, difference(text, input.value));
    text = input.value;
    remember();
  }

  /** Put text in place of a range, as one step to undo. `ranges` are those in it to keep. */
  function put(start, end, added, ranges = []) {
    follow();
    input.setSelectionRange(start, end);
    writing = true;
    insert(input, added);
    writing = false;
    text = input.value;
    const moved = added.length - (end - start);
    kept = [
      ...kept.map(k => ({ start: k.start, end: Math.min(k.end, start) })),
      ...ranges.map(k => ({ start: k.start + start, end: k.end + start })),
      ...kept.map(k => ({ start: Math.max(k.start, end) + moved, end: k.end + moved })),
    ].filter(k => k.start < k.end);
    keeping = true;
    remember();
    convert();
  }

  /** Paste at `start` what is in a Bijoy font, with the rest around it. False if nothing is. */
  function putHtml(data, start, end) {
    const runs = toBijoy() ? null : readBijoy(data?.getData('text/html') ?? '');
    if (!runs) return false;
    const ranges = [];
    let at = 0;
    for (const { text: { length }, bijoy } of runs) {
      if (!bijoy) ranges.push({ start: at, end: at + length });
      at += length;
    }
    put(start, end, runs.map(run => run.text).join(''), ranges);
    return true;
  }

  input.addEventListener('input', e => {
    if (writing) return;
    follow(e.inputType?.startsWith('history'));
    if (!text) keeping = true;
    convertSoon();
  });

  // Without Bijoy fonts, the browser puts in the plain text.
  input.addEventListener('paste', e => {
    if (putHtml(e.clipboardData, input.selectionStart, input.selectionEnd)) e.preventDefault();
  });
  input.addEventListener('drop', e => {
    const place = document.caretPositionFromPoint?.(e.clientX, e.clientY);
    if (place?.offsetNode === input && putHtml(e.dataTransfer, place.offset, place.offset)) e.preventDefault();
  });

  byId('keep-selected').addEventListener('click', () => {
    const { selectionStart: start, selectionEnd: end } = input;
    if (!input.value.slice(start, end).trim()) return toast(t('selectFirst'), { name: 'select' });
    const apart = k => k.end <= start || k.start >= end;
    const joined = [{ start, end }, ...kept.filter(k => !apart(k))];
    kept = [
      ...kept.filter(apart),
      { start: Math.min(...joined.map(k => k.start)), end: Math.max(...joined.map(k => k.end)) },
    ].sort((a, b) => a.start - b.start);
    keeping = true;
    remember();
    convert();
  });

  byId('note-kept').querySelector('button').addEventListener('click', () => {
    keeping = !keeping;
    convert();
  });

  byId('note-kind').querySelector('button').addEventListener('click', () => {
    byId(toBijoy() ? 'to-unicode' : 'to-bijoy').checked = true;
    refresh();
    input.focus();
  });

  byId('swap').addEventListener('click', () => {
    convert(); // a long text may still be waiting for it
    const ranges = [];
    let at = 0;
    for (const { text: { length }, foreign } of toBijoy() ? parts : []) {
      if (foreign) ranges.push({ start: at, end: at + length });
      at += length;
    }
    byId(toBijoy() ? 'to-unicode' : 'to-bijoy').checked = true;
    const result = output.value;
    refresh();
    if (result) put(0, input.value.length, result, ranges);
  });

  byId('bijoy-clear').addEventListener('click', () => {
    put(0, input.value.length, '');
    input.focus();
  });

  byId('bijoy-copy').addEventListener('click', () => {
    convert();
    if (!output.value) return toast(t('nothing'), { name: 'copy' });
    copyText(output.value, toBijoy() ? withFont(parts, FONT) : undefined);
  });

  for (const radio of document.querySelectorAll('[name=direction], [name=fonts]')) radio.addEventListener('change', refresh);

  function refresh() {
    const bijoy = toBijoy();
    byId('fonts').hidden = byId('bijoy-result-note').hidden = !bijoy;
    byId('plain-note').hidden = bijoy;
    byId('input-name').textContent = t(bijoy ? 'unicodeText' : 'bijoyText');
    input.placeholder = t(bijoy ? 'unicodePlaceholder' : 'bijoyPlaceholder');
    // In the font itself, if the computer has it.
    output.classList.toggle('in-bijoy', bijoy);
    output.lang = bijoy ? '' : 'bn';
    follow();
    convert();
  }
  return refresh;
}

// ---- stretches of text ----

/** Cut `text` so that the ranges stand on their own. */
function split(text, ranges) {
  const parts = [];
  let at = 0;
  for (const { start, end } of ranges) {
    if (start < at) continue;
    parts.push({ text: text.slice(at, start), foreign: false }, { text: text.slice(start, end), foreign: true });
    at = end;
  }
  parts.push({ text: text.slice(at), foreign: false });
  return parts.filter(part => part.text);
}

/**
 * Latin letters and English digits cannot be shown in a Bijoy font, so what
 * holds them, up to the next space or Bangla letter, is left as it is.
 */
export function apartFromLatin(text) {
  const ranges = [];
  for (const { 0: chunk, index } of text.matchAll(/[^\s\u0964\u0965\u0980-\u09ff\u200c\u200d]+/g)) {
    if (!/[A-Za-z0-9]/.test(chunk)) continue;
    const last = ranges.at(-1);
    if (last && /^[^\S\n]+$/.test(text.slice(last.end, index))) last.end = index + chunk.length;
    else ranges.push({ start: index, end: index + chunk.length });
  }
  return split(text, ranges);
}

/** Carry ranges over a change of the text around and in them. */
function shift(ranges, { at, removed, inserted }) {
  const end = at + removed;
  const added = inserted.length;
  const delta = added - removed;
  return ranges.map(range => {
    if (range.end <= at) return range;
    if (range.start >= end) return { start: range.start + delta, end: range.end + delta };
    if (range.start < at && range.end > end) return { start: range.start, end: range.end + delta };
    return { start: range.start < at ? range.start : at + added, end: range.end > end ? range.end + delta : at };
  }).filter(range => range.start < range.end);
}

/** Put text in place of the selection as a step of its own that can be undone. */
export function insert(area, text) {
  const { selectionStart: start, selectionEnd: end } = area;
  const from = document.activeElement;
  area.focus();
  if (!write(area, start, end, text)) area.setRangeText(text, start, end, 'end');
  if (from !== area && matchMedia('(pointer: coarse)').matches) area.blur(); // or the soft keyboard would come up
}

function brief(list) {
  const some = list.slice(0, 5).map(item => (item.length > 24 ? `${item.slice(0, 24)}…` : item).replace(/\s+/g, ' '));
  return `“${some.join('”, “')}”${list.length > some.length ? ' …' : ''}`;
}

const nameOf = c => (/[\p{C}\p{Z}]/u.test(c) ? `U+${c.codePointAt(0).toString(16).toUpperCase().padStart(4, '0')}` : c);

// ---- UTF-8 taken for Windows-1252, or for Latin-1, which differs in 80 to 9f ----

const READ = [...new TextDecoder('windows-1252').decode(Uint8Array.from({ length: 256 }, (_, i) => i))];
const BYTES = new Map(READ.map((c, i) => [c, i]));
const among = (first, last) =>
  `[${READ.slice(first, last + 1).join('')}${String.fromCharCode(first)}-${String.fromCharCode(last)}]`;
const NEXT = among(0x80, 0xbf);
/** Whole letters of UTF-8 only, because quotes, dashes and é that are meant can stand right beside them. */
const GARBLED = new RegExp(`(?:${[
  `[\xc2-\xdf]${NEXT}`,
  `\xe0${among(0xa0, 0xbf)}${NEXT}`,
  `[\xe1-\xec\xee\xef]${NEXT}{2}`,
  `\xed${among(0x80, 0x9f)}${NEXT}`,
  `\xf0${among(0x90, 0xbf)}${NEXT}{2}`,
  `[\xf1-\xf3]${NEXT}{3}`,
  `\xf4${among(0x80, 0x8f)}${NEXT}{2}`,
].join('|')})+`, 'g');

/**
 * Bangla letters read that way all begin with à¦ or à§: আমি is à¦†à¦®à¦¿. What
 * is no whole letter stays as it is.
 * @returns {{text: string, whole: boolean}|null} null if the text is something else
 */
export function repair(text) {
  const letters = text.match(/\u00e0[\u00a6\u00a7]/g)?.length ?? 0;
  // In Bijoy text the two can come together by chance, but not all the time.
  const share = letters * 3 / text.replace(/\s/g, '').length;
  if (!letters || share < (letters < 3 ? 0.5 : 0.1)) return null;
  const utf8 = new TextDecoder();
  const repaired = text.replace(GARBLED, stretch => utf8.decode(Uint8Array.from(stretch, c => BYTES.get(c) ?? c.charCodeAt(0))));
  // The beginning of a Bangla letter is left, or the sign for one that was lost even earlier.
  return { text: repaired, whole: !/\u00e0[\u00a6\u00a7]|\ufffd/.test(repaired) };
}
