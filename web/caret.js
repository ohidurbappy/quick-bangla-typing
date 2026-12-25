// Where in the textarea is the word being typed? A textarea will not say, so an
// invisible copy of its text is laid out on top of it and measured instead. The
// copy also draws the underline below the word.

export class CaretMirror {
  #mirror;
  #above = document.createElement('div');
  #before = document.createTextNode('');
  #word = document.createElement('mark');
  #after = document.createTextNode('');
  #aboveText = '';

  constructor(mirror) {
    this.#mirror = mirror;
    const line = document.createElement('div');
    line.append(this.#before, this.#word, this.#after);
    mirror.append(this.#above, line);
  }

  clear() {
    this.#mirror.hidden = true;
  }

  /** Mark `start..end` in `area` and return its last line's box in viewport coordinates. */
  measure(area, start, end) {
    const text = area.value;
    // Paragraphs above rarely change, so they keep their layout between keys.
    const from = text.lastIndexOf('\n', start - 1) + 1;
    const to = (text.indexOf('\n', end) + 1 || text.length + 1) - 1;
    const above = text.slice(0, from);
    if (above !== this.#aboveText) {
      this.#above.textContent = above;
      this.#aboveText = above;
    }
    this.#before.data = text.slice(from, start);
    this.#word.textContent = text.slice(start, end) || '\u200b';
    this.#after.data = text.slice(end, to);
    this.#mirror.hidden = false;
    this.#mirror.style.width = `${area.clientWidth}px`;
    this.#mirror.style.transform = `translateY(${-area.scrollTop}px)`;
    return [...this.#word.getClientRects()].at(-1);
  }
}
