// The Tools menu of the editor: finished text goes through a dialog, which shows
// what would change, and back into the editor as one step that can be undone.

import { datesOf, today } from './dates.js';
import { number, t } from './i18n.js';
import { convertInPieces } from './prose.js';
import { toast } from './ui.js';

const byId = id => document.getElementById(id);
const make = (tag, properties) => Object.assign(document.createElement(tag), properties);

/**
 * @param {object} page
 * @param {import('./composer.js').Composer} page.composer
 * @param {import('./bangla.js').Bangla} page.engine
 * @param {MediaQueryList} page.touch
 * @param {() => Promise<void>} page.settled when the engine works or has failed to load
 * @param {() => Promise<void>} page.retry loads the engine again
 * @param {() => void} page.reveal scrolls to the caret
 */
export function setUpTools({ composer, engine, touch, settled, retry, reveal }) {
  /** What a tool works on: the selection or else everything. Null, with a message, if that is blank. */
  function target() {
    // Without the focus, finishing the word being typed could not be undone.
    if (!touch.matches) {
      const from = document.activeElement;
      composer.area.focus({ preventScroll: true });
      composer.finish();
      from?.focus({ preventScroll: true });
    } else {
      composer.finish();
    }
    const { area } = composer;
    const { value, selectionStart, selectionEnd } = area;
    const selected = value.slice(selectionStart, selectionEnd).trim() !== '';
    const [start, end] = selected ? [selectionStart, selectionEnd] : [0, value.length];
    if (value.slice(start, end).trim()) return { area, value, start, end, selected, caret: selectionEnd };
    toast(t('nothing'), { name: 'tool' });
    return null;
  }

  /** @param {number} caret where it should be afterwards */
  function replace({ area, value }, start, end, text, caret, message) {
    if (composer.area !== area || area.value !== value) { // by another tab
      toast(t('changedMeanwhile'), { name: 'tool' });
      return;
    }
    const wasTyping = document.activeElement === area;
    const { scrollTop } = area;
    composer.replace(start, end, text);
    area.setSelectionRange(caret, caret);
    area.scrollTop = scrollTop;
    reveal();
    if (touch.matches && !wasTyping) area.blur(); // or the soft keyboard would come up
    toast(message, {
      name: 'tool',
      label: t('undo'),
      action() {
        area.focus({ preventScroll: true });
        document.execCommand('undo');
      },
    });
  }

  /** Dialogs, and what stops the work that goes on in them. */
  const running = new Map();

  function clear(dialog) {
    running.get(dialog)?.abort();
    dialog.querySelector('.changes').replaceChildren();
    for (const name of ['.where', '.tool-status']) dialog.querySelector(name).textContent = '';
    for (const name of ['.again', '.apply']) dialog.querySelector(name).hidden = true;
  }
  for (const dialog of document.querySelectorAll('.tool')) {
    // The event can come so late that the dialog is in use again.
    dialog.addEventListener('close', () => {
      if (!dialog.open) clear(dialog);
    });
  }

  /** Open `dialog` and run `work` in it, which may take its time until `signal` is aborted. */
  async function run(dialog, work) {
    let job = target();
    if (!job) return;
    clear(dialog);
    const stop = new AbortController();
    const { signal } = stop;
    running.set(dialog, stop);
    const again = dialog.querySelector('.again');
    const show = (text = '') => {
      const status = dialog.querySelector('.tool-status');
      if (status.textContent !== text) status.textContent = text;
    };
    const finish = async () => {
      dialog.querySelector('.leave').textContent = t('cancel');
      again.hidden = true;
      if (!engine.ready) {
        show(t('loading'));
        await settled();
        if (signal.aborted) return;
        // Words that waited for the engine have been written out by now.
        if (composer.area.value !== job.value) job = target() ?? job;
      }
      show();
      dialog.querySelector('.where').textContent = t(job.selected ? 'selection' : 'wholeText');
      try {
        await work(job, { signal, show });
      } catch (error) {
        console.warn('A tool failed:', error);
        if (!signal.aborted) show(t('toolFailed'));
      }
      if (!signal.aborted && dialog.querySelector('.apply').hidden) dialog.querySelector('.leave').textContent = t('close');
    };
    again.onclick = () => {
      retry();
      finish();
    };
    dialog.showModal();
    await finish();
  }

  async function banglish(job, { signal, show }) {
    const dialog = byId('banglish');
    const apply = dialog.querySelector('.apply');
    const text = job.value.slice(job.start, job.end);
    if (!engine.ready) {
      dialog.querySelector('.again').hidden = false;
      return show(t('loadFailed'));
    }
    if (!/[A-Za-z]/.test(text)) return show(t('noBanglish'));

    let rows = document.createDocumentFragment();
    const converted = await convertInPieces(text, piece => engine.convertPart(piece), {
      signal,
      onLine(from, to) {
        if (from === to) return;
        const row = make('li');
        row.append(make('del', { textContent: from }), make('ins', { textContent: to, lang: 'bn' }));
        rows.append(row);
      },
      onPause(part) {
        dialog.querySelector('.changes').append(rows);
        rows = document.createDocumentFragment();
        // In tens, because screen readers read out every change.
        show(part < 1 ? t('converting', { percent: number(Math.floor(part * 10) / 10, { style: 'percent' }) }) : '');
      },
    });
    if (!converted) return;
    if (converted.text === text) {
      dialog.querySelector('.changes').replaceChildren();
      return show(t('noBanglish'));
    }
    apply.hidden = false;
    apply.onclick = () => {
      dialog.close();
      const caret = job.selected ? converted.text.length : converted.caret(job.caret);
      replace(job, job.start, job.end, converted.text, job.start + caret, t('replaced'));
    };
  }

  async function fix(job, { show }) {
    const dialog = byId('fix');
    const apply = dialog.querySelector('.apply');
    await engine.loadTools(); // enough for most, if the dictionary did not load
    // The whole text is searched, because what stands around the selection matters too.
    const flaws = engine.findFlaws(job.value).filter(({ start, end }) => start >= job.start && end <= job.end);
    const boxes = showFlaws(dialog.querySelector('.changes'), job.value, flaws);
    if (!flaws.length) show(t('fixNone'));
    else if (!engine.ready) show(t('fixPartial'));

    const chosen = () => boxes.filter(({ box }) => box.checked).flatMap(({ flaws }) => flaws);
    const update = () => {
      const n = chosen().length;
      apply.hidden = !flaws.length;
      apply.disabled = !n;
      apply.textContent = t('applyFixes', { n });
    };
    update();
    dialog.querySelector('.changes').onchange = update;
    apply.onclick = () => {
      const edits = chosen().sort((a, b) => a.start - b.start);
      dialog.close();
      const [{ start }] = edits;
      const { end } = edits.at(-1);
      let text = '';
      let at = start;
      let caret = job.caret;
      for (const edit of edits) {
        text += job.value.slice(at, edit.start) + edit.to;
        at = edit.end;
        if (edit.end <= job.caret) caret += edit.to.length - (edit.end - edit.start);
        else if (edit.start < job.caret) caret += edit.start + edit.to.length - job.caret;
      }
      replace(job, start, end, text, caret, t('applied', { n: edits.length }));
    };
  }

  async function insertDate(form) {
    let dates;
    try {
      await engine.loadTools();
      dates = datesOf(engine, today());
    } catch { /* reported with a day that has none */ }
    const text = dates?.[form];
    if (!text) return toast(t('toolFailed'), { name: 'tool' });
    const { area } = composer;
    area.focus({ preventScroll: true });
    composer.finish();
    const { value, selectionStart: start, selectionEnd: end } = area;
    const lead = /[\p{L}\p{M}\p{N},;:।.?!)]$/u.test(value.slice(0, start)) ? ' ' : '';
    const tail = /^[\p{L}\p{N}(]/u.test(value.slice(end)) ? ' ' : '';
    composer.replace(start, end, lead + text + tail);
    reveal();
  }

  setUpMenu(byId('tools-open'), byId('tools-menu'), {
    opening() {
      // While the editor still has the focus, and with it the word that the arrow keys have highlighted.
      if (document.activeElement === composer.area) composer.finish();
    },
    async opened() {
      try {
        await engine.loadTools();
        const dates = datesOf(engine, today());
        byId('menu-date').textContent = dates.bangla;
        byId('menu-dates').textContent = dates.both;
      } catch { /* the items say what they do without an example */ }
    },
    chosen: item => ({
      banglish: () => run(byId('banglish'), banglish),
      fix: () => run(byId('fix'), fix),
      date: () => insertDate('bangla'),
      dates: () => insertDate('both'),
      download: () => byId('download').click(),
    })[item.dataset.tool]?.(),
  });
}

// ---- the list of changes ----

const HIDDEN = {
  '\u200b': 'charZwsp',
  '\u200c': 'charZwnj',
  '\u200d': 'charZwj',
  '\ufeff': 'charBom',
  '\u00ad': 'charShy',
  '\u00a0': 'charNbsp',
  ' ': 'charSpace',
};

/** Names for what cannot be seen in `text`. */
function hiddenIn(text) {
  return (text.match(/[\p{Cc}\p{Cf}\p{Z}]/gu) ?? []).map(c => {
    const code = `U+${c.codePointAt(0).toString(16).toUpperCase().padStart(4, '0')}`;
    return HIDDEN[c] ? t(HIDDEN[c]) : t('charOther', { code });
  });
}

/** The letters around a change, which make it recognisable. */
function wordAround(text, { start, end, to }) {
  const before = text.slice(Math.max(0, start - 40), start).match(/[\p{L}\p{M}\u200c\u200d]*$/u)[0];
  const after = text.slice(end, end + 40).match(/^[\p{L}\p{M}\u200c\u200d]*/u)[0];
  return { from: before + text.slice(start, end) + after, to: before + to + after };
}

/** A few whole words around a change. */
function placeOf(text, { start, end }) {
  const before = start > 30 ? text.slice(start - 30, start).replace(/^\S*\s/, '') : text.slice(0, start);
  const after = text.slice(end, end + 20).replace(/\s\S*$/, '');
  return (before + text.slice(start, end) + after).replace(/\s+/g, ' ');
}

/** How a change is shown. Changes that look the same here are decided together. */
function describe(text, flaw) {
  const from = text.slice(flaw.start, flaw.end);
  const { to, why } = flaw;
  if (why === 'letter') return { from, to };
  if (why === 'danda') return { from, to, example: placeOf(text, flaw) };
  if (why === 'invisible') {
    const was = hiddenIn(from);
    if (was.length) {
      return { from: was.join(', '), to: hiddenIn(to).join(', ') || t('removed'), inWords: true, example: wordAround(text, flaw).to };
    }
  }
  return wordAround(text, flaw);
}

/** @returns {{box: HTMLInputElement, flaws: object[]}[]} a tick box for every kind of change */
function showFlaws(place, text, flaws) {
  const sections = new Map();
  for (const flaw of flaws) {
    const { why, sure } = flaw;
    const section = sections.get(`${sure}${why}`) ?? { why, sure, n: 0, kinds: new Map() };
    sections.set(`${sure}${why}`, section);
    const shown = describe(text, flaw);
    const key = JSON.stringify([shown.from, shown.to]);
    const kind = section.kinds.get(key) ?? { shown, flaws: [] };
    section.kinds.set(key, kind);
    kind.flaws.push(flaw);
    section.n++;
  }

  const boxes = [];
  place.replaceChildren();
  for (const sure of [true, false]) {
    const part = [...sections.values()].filter(section => section.sure === sure);
    if (part.length) place.append(make('h3', { textContent: t(sure ? 'fixSure' : 'fixUnsure') }));
    for (const section of part) place.append(showSection(section, boxes));
  }
  return boxes;
}

function showSection({ why, sure, n, kinds }, boxes) {
  const name = `flaw${why[0].toUpperCase()}${why.slice(1)}`;
  const section = make('section', { className: 'flaw' });
  const all = make('input', { type: 'checkbox', checked: sure });
  const title = make('span', { className: 'flaw-title' });
  title.append(make('b', { textContent: t(name) }), make('small', { textContent: t(`${name}Why`) }));
  const head = make('label', { className: 'flaw-head' });
  head.append(all, title, times(n));

  const list = make('ul');
  const own = [...kinds.values()].sort((a, b) => b.flaws.length - a.flaws.length).map(({ shown, flaws }) => {
    const box = make('input', { type: 'checkbox', checked: sure });
    const change = make('span', { className: shown.inWords ? 'change in-words' : 'change' });
    const lang = shown.inWords ? '' : 'bn';
    change.append(make('del', { textContent: shown.from, lang }), ' → ', make('ins', { textContent: shown.to, lang }));
    if (shown.example) change.append(make('small', { textContent: shown.example, lang: 'bn' }));
    const label = make('label');
    label.append(box, change, times(flaws.length));
    const row = make('li');
    row.append(label);
    list.append(row);
    boxes.push({ box, flaws });
    return box;
  });
  section.append(head, list);
  section.addEventListener('change', ({ target }) => {
    if (target === all) {
      for (const box of own) box.checked = all.checked;
    } else {
      const ticked = own.filter(box => box.checked).length;
      all.checked = ticked === own.length;
      all.indeterminate = ticked > 0 && ticked < own.length;
    }
  });
  return section;
}

const times = n => make('span', { className: 'times', textContent: `×${number(n)}` });

// ---- the menu ----

function setUpMenu(button, menu, { opening, opened, chosen }) {
  let from = null; // what had the focus before
  const items = () => [...menu.querySelectorAll('[role=menuitem]')].filter(item => item.offsetParent);

  const close = () => {
    if (menu.hidden) return;
    menu.hidden = true;
    button.setAttribute('aria-expanded', 'false');
  };
  const open = () => {
    opening();
    from = document.activeElement === document.body ? button : document.activeElement;
    menu.hidden = false;
    button.setAttribute('aria-expanded', 'true');
    items()[0].focus();
    opened();
  };
  button.addEventListener('click', () => {
    if (menu.hidden) return open();
    close();
    from.focus();
  });
  menu.addEventListener('click', e => {
    const item = e.target.closest('[role=menuitem]');
    if (!item) return;
    close();
    from.focus({ preventScroll: true });
    chosen(item);
  });
  menu.addEventListener('keydown', e => {
    const all = items();
    const at = all.indexOf(document.activeElement);
    const go = { ArrowDown: at + 1, ArrowUp: at - 1, Home: 0, End: -1 }[e.key];
    if (go !== undefined) all.at(go % all.length).focus();
    else if (e.key === 'Escape') {
      close();
      from.focus();
    } else if (e.key === ' ' && all[at]?.localName === 'a') {
      all[at].click(); // only buttons do that by themselves
    } else return;
    e.preventDefault();
  });
  // A press must not take the focus from the item, which would close the menu before the click.
  menu.addEventListener('mousedown', e => e.preventDefault());
  button.addEventListener('mousedown', e => {
    if (!menu.hidden) e.preventDefault();
  });
  // Tab, or a click elsewhere.
  menu.addEventListener('focusout', e => {
    if (e.relatedTarget !== button && !menu.contains(e.relatedTarget)) close();
  });
}
