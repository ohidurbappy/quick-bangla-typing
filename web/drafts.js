// Drafts on this device. Each lives under its own key, so tabs working on
// different drafts never touch each other's, and one damaged entry costs
// nothing else.

import * as store from './store.js';

const PREFIX = 'draft.';

export const newId = () => Date.now().toString(36) + Math.random().toString(36).slice(2, 7);

export class Drafts {
  #records = new Map();
  /** Drafts that did not fit into storage and exist only in this page. */
  #unsaved = new Set();

  constructor() {
    for (const key of store.keys(PREFIX)) {
      this.#records.set(key.slice(PREFIX.length), parse(store.get(key)));
    }
    this.#importLegacy();
  }

  /** Ids and records, last edited first. */
  list() {
    return [...this.#records].map(([id, record]) => ({ id, ...record })).sort((a, b) => b.updated - a.updated);
  }

  get(id) {
    return this.#records.get(id);
  }

  /** What is on disk right now, which another tab may have written. */
  readFresh(id) {
    const raw = store.get(PREFIX + id);
    return raw === null ? undefined : parse(raw);
  }

  get full() {
    return this.#unsaved.size > 0;
  }

  /** False if it could not be stored; it is then kept in memory and tried again. */
  put(id, record) {
    this.#records.set(id, record);
    this.#unsaved.add(id);
    this.#flush();
    return !this.#unsaved.has(id);
  }

  remove(id) {
    store.remove(PREFIX + id);
    this.#records.delete(id);
    this.#unsaved.delete(id);
    this.#flush();
  }

  #flush() {
    for (const id of this.#unsaved) {
      if (store.set(PREFIX + id, JSON.stringify(this.#records.get(id)))) this.#unsaved.delete(id);
    }
  }

  /** Note a change made by another tab. Returns the draft's id if `key` was a draft. */
  noteForeign(key, value) {
    if (!key.startsWith(PREFIX)) return null;
    const id = key.slice(PREFIX.length);
    if (value === null) this.#records.delete(id);
    else this.#records.set(id, parse(value));
    return id;
  }

  /** Add drafts from a backup. Existing ones are never overwritten. Returns how many were added. */
  merge(records) {
    let added = 0;
    for (const { id, ...record } of records.map(r => ({ id: String(r?.id ?? newId()), ...clean(r) }))) {
      const mine = this.get(id);
      if (!record.text.trim() || mine?.text === record.text) continue;
      this.put(mine ? newId() : id, record);
      added++;
    }
    return added;
  }

  /**
   * The previous app kept `bangla-history`: up to ten snapshots, newest first,
   * mostly of one text as it grew. Snapshots that a newer one merely continues
   * are not worth a draft.
   */
  #importLegacy() {
    if (store.get('legacy-imported')) return;
    let snapshots;
    try {
      snapshots = JSON.parse(store.getForeign('bangla-history'));
    } catch { /* damaged beyond use, and still there under its own key */ }
    let done = true;
    if (Array.isArray(snapshots)) {
      const texts = snapshots.filter(s => typeof s === 'string' && s.trim());
      const kept = texts.filter((s, i) => !texts.slice(0, i).some(newer => newer.startsWith(s)));
      const now = Date.now();
      kept.forEach((text, i) => {
        const time = now - i * 1000;
        done = this.put(`legacy-${i}`, { text, caret: text.length, created: time, updated: time }) && done;
      });
    }
    if (done) store.set('legacy-imported', '1');
  }
}

export function titleOf(text) {
  return text.trimStart().split('\n', 1)[0].slice(0, 100);
}

/** An entry that is no longer a valid record is shown as it is rather than dropped. */
function parse(raw) {
  try {
    const record = JSON.parse(raw);
    if (typeof record.text === 'string') return clean(record);
  } catch { /* handled the same as a record without text */ }
  return clean({ text: raw });
}

function clean(record) {
  const number = (value, otherwise) => (Number.isFinite(value) ? value : otherwise);
  const text = typeof record?.text === 'string' ? record.text : '';
  const updated = number(record?.updated, 0);
  return {
    text,
    caret: Math.min(number(record?.caret, text.length), text.length),
    words: Array.isArray(record?.words) ? record.words.filter(w => Number.isInteger(w?.start) && Number.isInteger(w?.end)) : [],
    created: number(record?.created, updated),
    updated,
  };
}
