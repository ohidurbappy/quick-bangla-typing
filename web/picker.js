// The list of candidates: a popup at the caret, or on touch and narrow screens
// a strip above the keyboard. Both are the same elements, styled by app.css.

const GAP = 6;

/** Where the visible part of the page ends: a soft keyboard covers the rest. */
const visibleBottom = () => (visualViewport ? visualViewport.offsetTop + visualViewport.height : innerHeight);

export class Picker {
  #box;
  #list;
  #keep;
  #docked;
  #word = null;

  /** @param {{pick(i), keep()}} actions @param {{matches: boolean}} docked whether it is a strip */
  constructor(box, docked, actions) {
    this.#box = box;
    this.#docked = docked;
    this.#list = box.querySelector('[role=listbox]');
    this.#keep = box.querySelector('.keep');
    this.#list.addEventListener('click', e => {
      const option = e.target.closest('[role=option]');
      if (option) actions.pick([...this.#list.children].indexOf(option));
    });
    this.#keep.addEventListener('click', () => actions.keep());
  }

  hide() {
    this.#box.hidden = true;
    this.#word = null;
  }

  /** @returns the id of the highlighted option, or null */
  render(view, labels) {
    const word = view.next ? null : view.word;
    if (this.#box.hidden || word !== this.#word) {
      // Within one word the popup may grow but never shrinks back.
      this.#box.style.minWidth = this.#box.style.minHeight = '';
    }
    this.#word = word;
    this.#box.hidden = false;
    this.#box.classList.toggle('next', Boolean(view.next));
    this.#list.setAttribute('aria-label', view.next ? labels.next : labels.candidates);
    this.#list.setAttribute('aria-orientation', view.next || this.#docked.matches ? 'horizontal' : 'vertical');
    this.#keep.hidden = Boolean(view.next);
    this.#keep.title = labels.keep;
    this.#keep.lastElementChild.textContent = view.typed ?? '';

    this.#list.replaceChildren(...view.items.map((item, i) => option(item, i, view, labels)));
    const active = this.#list.children[view.active];
    if (active && view.active > 0) active.scrollIntoView({ block: 'nearest', inline: 'nearest' });
    else this.#list.scrollLeft = 0;
    return active?.id ?? null;
  }

  /** How many pixels are missing for the popup to fit below `line`. */
  shortage(line) {
    return this.#docked.matches ? 0 : line.bottom + GAP + this.#box.offsetHeight - (visibleBottom() - GAP);
  }

  /** Put the popup next to `line`, a box in viewport coordinates, as long as that is inside `view`. */
  place(line, view) {
    const { style } = this.#box;
    if (this.#docked.matches) {
      style.cssText = '';
      return;
    }
    // Scrolled out of sight: keep it measured but do not let it float around.
    style.visibility = line.bottom < view.top || line.top > view.bottom ? 'hidden' : '';
    const { offsetWidth: width, offsetHeight: height } = this.#box;
    const lowest = visibleBottom() - GAP - height;
    if (this.#word) {
      style.minWidth = `${width}px`;
      style.minHeight = `${height}px`;
    }
    const below = line.bottom + GAP;
    const above = line.top - GAP - height;
    const top = below <= lowest || above < 0 ? Math.min(below, lowest) : above;
    const left = Math.min(line.left - GAP, view.right - width - GAP);
    style.top = `${Math.round(top)}px`;
    style.left = `${Math.round(Math.max(view.left + GAP, left))}px`;
  }
}

function option(item, i, view, labels) {
  const el = document.createElement('div');
  el.id = `candidate-${i}`;
  el.className = `option ${item.kind ?? ''}`;
  el.setAttribute('role', 'option');
  el.setAttribute('aria-selected', String(i === view.active));
  if (!view.next) {
    const key = document.createElement('span');
    key.className = 'key';
    key.setAttribute('aria-hidden', 'true');
    key.textContent = i + 1;
    el.append(key);
  }
  const word = document.createElement('span');
  word.className = 'word';
  word.lang = 'bn';
  word.textContent = item.text;
  el.append(word);
  if (item.kind === 'completion') {
    el.title = labels.completion;
    el.append(icon('i-longer'));
  }
  return el;
}

export function icon(id) {
  const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
  const use = document.createElementNS('http://www.w3.org/2000/svg', 'use');
  use.setAttribute('href', `#${id}`);
  svg.setAttribute('aria-hidden', 'true');
  svg.append(use);
  return svg;
}
