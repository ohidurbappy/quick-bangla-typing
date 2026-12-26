// Ties the editor, the drafts and the controls together.

import { Bangla } from './bangla.js';
import { CaretMirror } from './caret.js';
import { Composer } from './composer.js';
import { countCharacters, countWords } from './count.js';
import { Drafts, newId, titleOf } from './drafts.js';
import { setUpTools } from './editor-tools.js';
import { fillHelp } from './help.js';
import { ago, defaultLanguage, number, t, translate } from './i18n.js';
import { icon, Picker } from './picker.js';
import * as store from './store.js';
import { confirm, copyText, dismissToast, saveFile, setUpDialogs, toast } from './ui.js';
import { keepUpToDate } from './updates.js';

const byId = id => document.getElementById(id);
const app = byId('app');

const touch = matchMedia('(pointer: coarse)');
/** Must match the queries of the same name in app.css. */
const docked = matchMedia('(pointer: coarse), (max-width: 640px)');
const narrow = matchMedia('(max-width: 800px)');

const SEARCH_FROM = 8;

const settings = {
  theme: 'system',
  lang: defaultLanguage(),
  size: 22,
  learning: true,
  predictions: true,
  panel: false,
  ...store.getJson('settings'),
};

/** Run `task` within `wait` ms of being asked, however often that is; `.flush()` runs it now. */
function soon(task, wait) {
  let timer = null;
  const run = () => {
    if (timer === null) return;
    clearTimeout(timer);
    timer = null;
    task();
  };
  const schedule = () => {
    timer ??= setTimeout(run, wait);
  };
  schedule.flush = run;
  return schedule;
}

const drafts = new Drafts();

// ---- editor ----

const engine = new Bangla();
const mirror = new CaretMirror(byId('mirror'));
const picker = new Picker(byId('picker'), docked, {
  pick: i => composer.pick(i),
  keep: () => composer.keep(),
});
const composer = new Composer(byId('area'), engine, {
  changed() {
    dismissToast('tool'); // its Undo would now take back something else
    dirty = true;
    saveSoon();
    countSoon();
  },
  show: showView,
  learned: () => saveLearnedSoon(),
  learning: () => settings.learning,
  predicting: () => settings.predictions,
  touch: () => touch.matches,
});

function showView(view) {
  const { area } = composer;
  app.classList.toggle('choosing', view !== null);
  if (view) {
    const active = picker.render(view, { candidates: t('candidates'), next: t('next'), keep: t('keep'), completion: t('completion') });
    if (active) area.setAttribute('aria-activedescendant', active);
    else area.removeAttribute('aria-activedescendant');
    placePicker(true);
  } else {
    picker.hide();
    mirror.clear();
    area.removeAttribute('aria-activedescendant');
  }
}

function placePicker(mayScroll = false) {
  const { area, view } = composer;
  if (!view) return;
  const { start, end } = view.next ? { start: view.at, end: view.at } : view.word;
  let line = mirror.measure(area, start, end);
  // At the end of the text, scroll on rather than cover what was just written.
  const lack = picker.shortage(line);
  if (mayScroll && lack > 0 && end === area.value.length) {
    area.scrollTop += lack;
    line = mirror.measure(area, start, end);
  }
  picker.place(line, byId('editor').getBoundingClientRect());
}

/** Scroll so that the caret is comfortably in view. */
function revealCaret() {
  const { area, state: { caret } } = composer;
  const line = mirror.measure(area, caret, caret);
  const room = byId('editor').getBoundingClientRect();
  if (line.top < room.top || line.bottom + line.height > room.bottom) {
    area.scrollTop += line.top - room.top - room.height / 3;
  }
  if (!composer.view) mirror.clear();
}

byId('editor').addEventListener('scroll', () => placePicker(), { capture: true, passive: true });
new ResizeObserver(() => placePicker()).observe(byId('editor'));
docked.addEventListener('change', () => placePicker());

function toggleLanguage() {
  composer.toggleLanguage();
  byId('mode').setAttribute('aria-checked', String(composer.bangla));
}

document.addEventListener('keydown', e => {
  // Ctrl+M is what the previous version used, and works on a Mac.
  const toggles = e.code === 'Space' || e.key.toLowerCase() === 'm';
  if (e.ctrlKey && !e.altKey && !e.metaKey && !e.shiftKey && toggles && !document.querySelector('dialog[open]')) {
    e.preventDefault();
    toggleLanguage();
  }
});
byId('mode').addEventListener('click', toggleLanguage);

// Buttons around the text must not take the focus: that would close the soft
// keyboard and lose the word being typed.
for (const part of [byId('foot'), byId('bar')]) {
  part.addEventListener('mousedown', e => {
    if (document.activeElement === composer.area) e.preventDefault();
  });
}

const countSoon = soon(() => {
  const text = composer.area.value;
  byId('count').replaceChildren(
    Object.assign(document.createElement('span'), { textContent: t('words', { n: countWords(text) }) }),
    Object.assign(document.createElement('span'), { textContent: t('characters', { n: countCharacters(text) }) }),
  );
}, 150);

// ---- engine and status line ----

let loading = null; // null once settled, else the text to show
let loadFailed = false;

function showStatus() {
  const problem = loadFailed ? 'loadFailed' : drafts.full ? 'full' : store.persistent ? null : 'notPersistent';
  byId('status').textContent = loading ?? (problem ? t(problem) : '');
  byId('status').classList.toggle('problem', !loading && problem !== null);
  byId('retry').hidden = !loadFailed;
  app.classList.toggle('busy', Boolean(loading ?? problem));
}

/** Resolves when the engine works or has failed. */
let settled;

function loadEngine() {
  settled = startEngine();
  return settled;
}

async function startEngine() {
  loadFailed = false;
  loading = t('loading');
  showStatus();
  try {
    await engine.load(part => {
      // In tens, because screen readers read out every change.
      const text = t('loadingPart', { percent: number(Math.floor(part * 10) / 10, { style: 'percent' }) });
      if (text === loading) return;
      loading = text;
      showStatus();
    });
    engine.importLearned(store.get('learned') ?? '');
    engine.suggest('', 'a', 1); // the first call is slow; better now than under the user's first key
    composer.engineReady();
  } catch (error) {
    console.warn('Loading the engine failed:', error);
    loadFailed = true;
  }
  loading = null;
  showStatus();
}
byId('retry').addEventListener('click', loadEngine);

const saveLearnedSoon = soon(() => store.set('learned', engine.exportLearned()), 1000);

// ---- drafts ----

let current; // id of the open draft, which exists in storage only once it has text
let savedText = ''; // its text in storage as far as this tab knows
let dirty = false;

const saveSoon = soon(save, 500);

function open(id) {
  save();
  const draft = drafts.get(id) ?? { text: '' };
  current = id;
  savedText = drafts.readFresh(id)?.text ?? '';
  composer.load(draft);
  dismissToast('tool');
  revealCaret();
  dirty = false;
  rememberCurrent();
  countSoon();
  countSoon.flush();
  showDrafts();
}

function rememberCurrent() {
  store.set('current', current);
  try {
    sessionStorage.setItem('bangla-keyboard.current', current); // so a reloaded tab keeps its own
  } catch { /* the shared value has to do */ }
}

function lastOpened() {
  let mine = null;
  try {
    mine = sessionStorage.getItem('bangla-keyboard.current');
  } catch { /* fall back to the shared value */ }
  return [mine, store.get('current')].find(id => id && drafts.get(id)) ?? drafts.list()[0]?.id ?? newId();
}

function save() {
  const { text, caret, words } = composer.state;
  const stored = drafts.readFresh(current);
  if (!dirty && (stored?.text !== text || stored.caret === caret)) return;
  if (dirty && stored && stored.text !== savedText && stored.text !== text) {
    current = newId();
    rememberCurrent();
    toast(t('conflict'));
  }
  if (!text.trim()) {
    drafts.remove(current);
    savedText = '';
    dirty = false;
  } else {
    const updated = dirty ? Date.now() : stored.updated;
    if (drafts.put(current, { text, caret, words, created: stored?.created ?? updated, updated })) {
      savedText = text;
      dirty = false;
    }
  }
  showStatus();
  showDrafts();
}

function saveEverything() {
  composer.teach();
  saveLearnedSoon.flush();
  save();
}
addEventListener('pagehide', saveEverything);
document.addEventListener('visibilitychange', () => {
  if (document.hidden) saveEverything();
});

store.onForeignChange((key, value) => {
  if (key === 'learned' && engine.ready) engine.importLearned(value ?? '');
  if (key === 'settings') {
    Object.assign(settings, store.getJson('settings'));
    applySettings();
  }
  const id = drafts.noteForeign(key, value);
  if (!id) return;
  if (id === current && !dirty) {
    const draft = drafts.get(id);
    savedText = draft?.text ?? '';
    if (draft && draft.text !== composer.area.value) {
      composer.adopt(draft.text, draft.words);
      dismissToast('tool'); // its Undo belongs to the old textarea
      dirty = false;
      countSoon();
    }
  }
  showDrafts();
});

function showDrafts() {
  // Rebuilding the list under a pressed button would swallow the click, which updates it anyway.
  if (!app.classList.contains('panel-open') || byId('drafts').matches(':active')) return;
  const all = drafts.list();
  const wanted = byId('search').value.trim().toLowerCase();
  const found = wanted ? all.filter(d => d.text.toLowerCase().includes(wanted)) : all;
  byId('search').hidden = all.length < SEARCH_FROM && !wanted;
  byId('drafts-empty').hidden = found.length > 0;
  byId('drafts-empty').textContent = t(wanted ? 'noMatches' : 'noDrafts');
  const focused = byId('drafts').contains(document.activeElement) ? document.activeElement.dataset : null;
  byId('drafts').replaceChildren(...found.map(draftRow));
  if (focused?.id) byId('drafts').querySelector(`[data-id="${focused.id}"]`)?.focus();
  if (focused?.remove) byId('drafts').querySelector(`[data-remove="${focused.remove}"]`)?.focus();
}

function draftRow({ id, text, updated }) {
  const row = document.createElement('li');
  const title = titleOf(text);
  const choose = document.createElement('button');
  choose.className = 'draft';
  choose.dataset.id = id;
  if (id === current) choose.setAttribute('aria-current', 'true');
  choose.append(
    Object.assign(document.createElement('span'), { className: 'draft-title', textContent: title, lang: 'bn' }),
    Object.assign(document.createElement('time'), { textContent: ago(updated) }),
  );
  const remove = Object.assign(document.createElement('button'), { className: 'icon-button', title: t('deleteDraft', { title }) });
  remove.setAttribute('aria-label', remove.title);
  remove.dataset.remove = id;
  remove.append(icon('i-delete'));
  row.append(choose, remove);
  return row;
}

byId('drafts').addEventListener('click', e => {
  const button = e.target.closest('button');
  if (button?.dataset.remove) {
    deleteDraft(button.dataset.remove);
  } else if (button) {
    open(button.dataset.id);
    if (narrow.matches) showPanel(false);
    focusText();
  }
});
byId('search').addEventListener('input', showDrafts);

function deleteDraft(id) {
  save();
  const draft = drafts.get(id);
  const wasOpen = id === current;
  drafts.remove(id);
  if (wasOpen) open(drafts.list()[0]?.id ?? newId());
  else showDrafts();
  (byId('drafts').querySelector('.draft') ?? byId('panel')).focus();
  toast(t('deleted'), {
    name: 'deleted',
    label: t('undo'),
    action() {
      drafts.put(id, draft);
      showStatus();
      if (wasOpen) open(id);
      else showDrafts();
    },
  });
}

byId('new').addEventListener('click', () => {
  open(newId());
  if (narrow.matches) showPanel(false);
  composer.area.focus();
});

/** On a phone, focus would bring up the keyboard unasked. */
function focusText() {
  if (!touch.matches) composer.area.focus();
}

function showPanel(show) {
  if (show) save(); // so that the list is up to date
  app.classList.toggle('panel-open', show);
  byId('panel-open').setAttribute('aria-expanded', String(show));
  const modal = show && narrow.matches;
  for (const part of [byId('bar'), byId('editor'), byId('foot')]) part.inert = modal;
  if (!narrow.matches) {
    settings.panel = show;
    keepSettings();
  }
  showDrafts();
  if (modal) byId('panel').focus();
}

function closePanel() {
  const hadFocus = byId('panel').contains(document.activeElement);
  showPanel(false);
  if (hadFocus) byId('panel-open').focus();
}
byId('panel-open').addEventListener('click', () => showPanel(!app.classList.contains('panel-open')));
byId('panel-close').addEventListener('click', closePanel);
byId('scrim').addEventListener('click', closePanel);
byId('panel').addEventListener('keydown', e => {
  if (e.key === 'Escape') closePanel();
});
narrow.addEventListener('change', () => showPanel(!narrow.matches && settings.panel));
setInterval(showDrafts, 60_000); // "2 minutes ago" goes stale

// ---- getting text out ----

function finishedText() {
  composer.finish();
  const text = composer.area.value;
  if (text.trim()) return text;
  toast(t('nothing'), { name: 'copy' });
  return null;
}

byId('copy').addEventListener('click', () => {
  const text = finishedText();
  if (text !== null) copyText(text);
});

byId('share').hidden = !navigator.share;
byId('share').addEventListener('click', () => {
  const text = finishedText();
  if (text !== null) navigator.share({ text }).catch(() => {}); // dismissed
});

byId('download').addEventListener('click', () => {
  const text = finishedText();
  if (text === null) return;
  const name = titleOf(text).slice(0, 40).replace(/[\\/:*?"<>|\p{Cc}]/gu, ' ').trim() || 'bangla';
  saveFile(`${name}.txt`, text, 'text/plain;charset=utf-8');
});

// ---- tools ----

setUpTools({
  composer,
  engine,
  touch,
  settled: () => settled,
  retry: loadEngine,
  reveal: revealCaret,
});

// ---- backup ----

const learnedNow = () => (engine.ready ? engine.exportLearned() : store.get('learned') ?? '');

byId('export').addEventListener('click', () => {
  saveEverything();
  const backup = { app: 'bangla-keyboard', version: 1, saved: new Date().toISOString(), drafts: drafts.list(), learned: learnedNow() };
  saveFile(`bangla-keyboard-${backup.saved.slice(0, 10)}.json`, JSON.stringify(backup, null, 1), 'application/json');
});

byId('import').addEventListener('click', () => byId('import-file').click());
byId('import-file').addEventListener('change', async e => {
  const [file] = e.target.files;
  e.target.value = '';
  if (!file) return;
  byId('settings').close();
  let backup;
  try {
    backup = JSON.parse(await file.text());
  } catch { /* reported with the other wrong files */ }
  if (backup?.app !== 'bangla-keyboard' || !Array.isArray(backup.drafts)) {
    toast(t('restoreFailed'));
    return;
  }
  saveEverything();
  // Later lines win, so what this device has learned is not set back.
  const learned = `${typeof backup.learned === 'string' ? backup.learned : ''}\n${learnedNow()}`;
  if (engine.ready) engine.importLearned(learned);
  const n = drafts.merge(backup.drafts);
  const complete = store.set('learned', learned) && !drafts.full;
  toast(complete ? t('restored', { n }) : t('restoreFull'));
  showStatus();
  if (composer.area.value.trim()) showDrafts();
  else open(lastOpened());
});

// ---- settings ----

const keepSettings = () => store.set('settings', JSON.stringify(settings));

function applySettings() {
  window.applyTheme(settings.theme);
  translate(settings.lang);
  fillHelp(byId('keys'), byId('letters'));
  document.documentElement.style.setProperty('--text-size', `${settings.size / 16}rem`);
  for (const input of byId('settings').querySelectorAll('input[name]')) {
    if (input.type === 'radio') input.checked = settings[input.name] === input.value;
    else if (input.type === 'checkbox') input.checked = settings[input.name];
    else input.value = settings[input.name];
  }
  showLearned();
  countSoon();
  countSoon.flush();
  showStatus();
  showDrafts();
  placePicker();
}

function showLearned() {
  const n = learnedNow().match(/^\d+\t\d+\tw\t/gm)?.length ?? 0;
  byId('learned').textContent = t('learned', { n });
  byId('clear').disabled = n === 0;
}

byId('settings').addEventListener('input', ({ target }) => {
  if (!target.name) return;
  if (target.type === 'checkbox') settings[target.name] = target.checked;
  else settings[target.name] = target.type === 'range' ? Number(target.value) : target.value;
  keepSettings();
  applySettings();
});

byId('settings-open').addEventListener('click', () => {
  composer.teach();
  showLearned();
  byId('settings').showModal();
});
byId('help-open').addEventListener('click', () => byId('help').showModal());

byId('clear').addEventListener('click', async () => {
  if (!(await confirm(t('clearQuestion'), t('clearYes')))) return;
  if (engine.ready) engine.importLearned('');
  store.remove('learned');
  showLearned();
});

let installPrompt = null;
const installers = document.querySelectorAll('.install');

function offerInstall(prompt) {
  installPrompt = prompt;
  for (const el of installers) el.hidden = !prompt;
}
addEventListener('beforeinstallprompt', e => {
  e.preventDefault();
  offerInstall(e);
});
addEventListener('appinstalled', () => offerInstall(null));
for (const el of installers) {
  el.addEventListener('click', e => {
    if (!e.target.closest('button')) return;
    installPrompt.prompt(); // good for one use
    offerInstall(null);
  });
}

// ---- soft keyboard ----

/** Fit the app into what the soft keyboard leaves visible, so the strip sits right on top of it. */
function fitViewport() {
  const { height, offsetTop, scale } = visualViewport;
  if (scale > 1.01) return; // zoomed in by the user: that is not a keyboard
  app.style.setProperty('--top', `${offsetTop}px`);
  app.style.setProperty('--height', `${height}px`);
  if (document.activeElement === composer.area) revealCaret();
}
if (window.visualViewport) {
  visualViewport.addEventListener('resize', fitViewport);
  visualViewport.addEventListener('scroll', fitViewport);
  fitViewport();
}

// ---- start ----

setUpDialogs();
applySettings();
open(lastOpened());
showPanel(settings.panel && !narrow.matches);
focusText();
// The worker fetches the same files; after the engine they come from the browser's cache.
loadEngine().then(() => keepUpToDate(apply => {
  toast(t('update'), { name: 'update', label: t('reload'), action: apply, sticky: true });
}));
