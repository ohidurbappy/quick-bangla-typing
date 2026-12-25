// Bangla typing for any <textarea> or text <input>, on any page.
// Guide: docs/api.md.
//
//   import { attach } from 'https://ohidurbappy.github.io/bangla-keyboard/web/attach.js';
//   attach(document.querySelector('textarea'));

import { Bangla } from './bangla.js';
import { CaretMirror } from './caret.js';
import { Composer } from './composer.js';
import { Picker } from './picker.js';

export { Bangla };

const LABELS = {
  candidates: 'Bangla words',
  next: 'Next word',
  keep: 'Keep the English letters (Esc)',
  completion: 'Longer than what you typed',
};

/** What the browser should not do to roman letters that stand for Bangla. */
const PLAIN = { autocomplete: 'off', autocorrect: 'off', autocapitalize: 'off', spellcheck: 'false' };

/** What decides where the text of a field goes. */
const TEXT_STYLE = [
  'direction', 'font-family', 'font-feature-settings', 'font-kerning', 'font-size', 'font-stretch', 'font-style',
  'font-variant', 'font-weight', 'letter-spacing', 'line-height', 'overflow-wrap', 'padding-bottom', 'padding-left',
  'padding-right', 'padding-top', 'tab-size', 'text-align', 'text-indent', 'text-transform', 'white-space',
  'word-break', 'word-spacing',
];

const STYLE = `
:host { all: initial; position: fixed; top: 0; left: 0;
  --accent: var(--bangla-accent, light-dark(#0b6b52, #62c4a4));
  --soft: var(--bangla-highlight, light-dark(#e1eee9, #1f3a32));
  --surface: var(--bangla-surface, light-dark(#fff, #23211e));
  --ink: var(--bangla-ink, light-dark(#1f1d1a, #ece8e1));
  --quiet: var(--bangla-quiet, light-dark(#67625a, #a79f94));
  --line: var(--bangla-line, light-dark(#e2ded5, #37332e));
  --font: var(--bangla-font, "Noto Sans Bengali", "Kohinoor Bangla", "Bangla Sangam MN", "Nirmala UI", Vrinda, sans-serif); }
[hidden] { display: none !important; }
.mirror { position: fixed; box-sizing: border-box; visibility: hidden; pointer-events: none; }
.say { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); }
.picker { position: fixed; box-sizing: border-box; width: max-content; min-width: 210px; max-width: min(400px, 100vw - 12px);
  display: flex; flex-direction: column; padding: 5px; border: 1px solid var(--line); border-radius: 10px;
  background: var(--surface); color: var(--ink); box-shadow: 0 8px 24px rgb(0 0 0 / 16%);
  font: 14px/1.5 system-ui, sans-serif; user-select: none; -webkit-user-select: none; }
.option { display: flex; align-items: center; gap: 10px; min-height: 32px; padding: 0 10px; border-radius: 6px;
  font: 17px/1.6 var(--font); cursor: pointer; }
.picker:not(.next) .option:first-child { min-height: 42px; font-size: 22px; font-weight: 600; }
.word, .keep span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.key { min-width: 12px; color: var(--quiet); font: 12px/1 system-ui, sans-serif; }
.completion .word { color: var(--quiet); }
.option svg { width: 14px; height: 14px; margin-left: auto; color: var(--quiet);
  fill: none; stroke: currentColor; stroke-width: 1.75; stroke-linecap: round; stroke-linejoin: round; }
.option:hover, .option[aria-selected=true] { background: var(--soft); }
.option[aria-selected=true] :is(.word, .key) { color: var(--accent); }
.keep { all: unset; display: flex; gap: 8px; margin-top: auto; padding: 5px 9px 2px; border-top: 1px solid var(--line);
  color: var(--quiet); cursor: pointer; }
kbd { font: inherit; }
.keep:hover { color: var(--ink); }
.next { min-width: 0; padding: 2px; box-shadow: none; }
.next .candidates { display: flex; }
.next .option { min-height: 30px; font-size: 16px; color: var(--quiet); }
@media (pointer: coarse) {
  .candidates { display: flex; overflow-x: auto; scrollbar-width: none; }
  .option, .picker:not(.next) .option:first-child { flex: none; min-height: 46px; padding: 0 14px; font-size: 19px; }
  .key, .option svg, kbd { display: none; }
}`;

const MARKUP = `
<svg hidden><symbol id="i-longer" viewBox="0 0 24 24"><path d="M5 12h13M13 7l5 5-5 5"/></symbol></svg>
<div class="mirror" aria-hidden="true" hidden></div>
<div class="say" aria-live="polite"></div>
<div class="picker" hidden>
  <div class="candidates" role="listbox"></div>
  <button class="keep" type="button" tabindex="-1"><kbd>Esc</kbd> <span></span></button>
</div>`;

const fields = new WeakMap();
let shared = null;

/**
 * Let the user type Bangla in `field`. Ctrl+Space switches to English and back.
 *
 * @param {HTMLTextAreaElement|HTMLInputElement} field an input must be of type text or search
 * @param {object} [options]
 * @param {Bangla} [options.engine] the engine to use; all fields share one by default
 * @param {boolean} [options.enabled] false to start in English
 * @param {boolean} [options.shortcut] false to leave Ctrl+Space alone
 * @param {boolean} [options.learning] false not to learn from what is written
 * @param {boolean} [options.predictions] false not to suggest next words
 * @param {(enabled: boolean) => void} [options.onToggle] the language changed
 * @param {() => void} [options.onLearn] there is something new in `engine.exportLearned()`
 * @param {Partial<typeof LABELS>} [options.labels] texts for screen readers and tooltips
 * @returns {Field} the same one if the field is attached already
 */
export function attach(field, options = {}) {
  if (!fields.has(field)) fields.set(field, new Field(field, options));
  return fields.get(field);
}

export class Field {
  /** @type {Bangla} */
  engine;

  /** Settles when suggestions work. Until then, and if it fails, letters stay as typed. */
  ready;

  #area;
  #options;
  #composer;
  #picker;
  #caret;
  #mirror;
  #say;
  #host = document.createElement('bangla-typing');
  #attributes;
  #end = new AbortController();

  /** @private use `attach` */
  constructor(area, options) {
    if (!['textarea', 'text', 'search'].includes(area?.type)) {
      throw new TypeError('attach() needs a <textarea> or a text <input>');
    }
    this.#area = area;
    this.#options = { enabled: true, shortcut: true, learning: true, predictions: true, ...options };
    this.engine = options.engine ?? (shared ??= new Bangla());

    this.#attributes = Object.keys(PLAIN).map(name => [name, area.getAttribute(name)]);
    for (const [name, value] of Object.entries(PLAIN)) area.setAttribute(name, value);

    this.#build();
    this.#composer = new Composer(area, this.engine, {
      changed() {},
      show: view => this.#show(view),
      learned: () => this.#options.onLearn?.(),
      learning: () => this.#options.learning,
      predicting: () => this.#options.predictions,
      touch: () => matchMedia('(pointer: coarse)').matches,
    }, this.#end.signal);
    this.#composer.bangla = this.#options.enabled;
    this.#listen();

    this.ready = this.engine.load().then(() => {
      if (!this.#end.signal.aborted) this.#composer.engineReady();
    });
    this.ready.catch(() => {}); // for whoever does not ask
  }

  /** Whether Bangla is on. */
  get enabled() {
    return this.#composer.bangla;
  }

  set enabled(on) {
    if (on !== this.enabled) this.toggle();
  }

  toggle() {
    this.#composer.toggleLanguage();
    this.#options.onToggle?.(this.enabled);
  }

  /** Write out the word in progress, for when the page is about to read the text. */
  finish() {
    this.#composer.finish();
  }

  /** Give the field back as it was. */
  detach() {
    this.finish();
    this.#composer.teach();
    this.#end.abort();
    this.#host.remove();
    for (const [name, value] of this.#attributes) {
      if (value === null) this.#area.removeAttribute(name);
      else this.#area.setAttribute(name, value);
    }
    fields.delete(this.#area);
  }

  #build() {
    // The host page's styles stay out, and its content policy cannot object to
    // a style sheet made by script.
    this.#host.popover = 'manual'; // above everything, whatever the page's z-index
    const root = this.#host.attachShadow({ mode: 'open' });
    const sheet = new CSSStyleSheet();
    sheet.replaceSync(STYLE);
    root.adoptedStyleSheets = [sheet];
    root.innerHTML = MARKUP;
    this.#mirror = root.querySelector('.mirror');
    this.#say = root.querySelector('.say');
    this.#caret = new CaretMirror(this.#mirror);
    this.#picker = new Picker(root.querySelector('.picker'), { matches: false }, {
      pick: i => this.#composer.pick(i),
      keep: () => this.#composer.keep(),
    });
  }

  #listen() {
    const { signal } = this.#end;
    // A click must not take the focus from the field.
    this.#host.addEventListener('mousedown', e => e.preventDefault(), { signal });
    this.#area.addEventListener('keydown', e => {
      if (this.#options.shortcut && e.code === 'Space' && e.ctrlKey && !e.altKey && !e.metaKey && !e.shiftKey) {
        e.preventDefault();
        this.toggle();
      }
    }, { signal });
    // Whoever leaves the field, by the Send button for one, is done with the word.
    // Leaving the window does not count: the field is still the active one then.
    this.#area.addEventListener('blur', () => {
      if (this.#area.getRootNode().activeElement === this.#area) return;
      this.finish();
      this.#host.remove();
    }, { signal, capture: true });
    const place = () => this.#place();
    addEventListener('scroll', place, { signal, capture: true, passive: true });
    addEventListener('resize', place, { signal });
    globalThis.visualViewport?.addEventListener('resize', place, { signal });
  }

  #show(view) {
    if (!view) {
      this.#picker.hide();
      this.#caret.clear();
      this.#say.textContent = '';
      return;
    }
    if (!this.#host.isConnected) {
      // Everything outside an open modal dialog is out of reach.
      (this.#area.closest('dialog') ?? document.body).append(this.#host);
      this.#host.showPopover?.();
      const scheme = getComputedStyle(this.#area).colorScheme;
      this.#host.style.colorScheme = scheme === 'normal' ? 'light' : scheme;
    }
    this.#picker.render(view, { ...LABELS, ...this.#options.labels });
    this.#say.textContent = view.items[view.active]?.text ?? '';
    this.#place();
  }

  #place() {
    const { view } = this.#composer;
    if (!view) return;
    const area = this.#area;
    const box = area.getBoundingClientRect();
    const style = getComputedStyle(area);
    for (const name of TEXT_STYLE) this.#mirror.style.setProperty(name, style.getPropertyValue(name));
    if (area.type !== 'textarea') this.#mirror.style.setProperty('white-space', 'pre');
    this.#mirror.style.left = `${box.left + area.clientLeft - area.scrollLeft}px`;
    this.#mirror.style.top = `${box.top + area.clientTop}px`;

    const { start, end } = view.next ? { start: view.at, end: view.at } : view.word;
    let line = this.#caret.measure(area, start, end);
    // The browser centres the one line of an input by its own rules.
    if (area.type !== 'textarea') line = { left: line.left, top: box.top, bottom: box.bottom };
    this.#picker.place(line, { left: 0, right: innerWidth, top: box.top, bottom: box.bottom });
  }
}
