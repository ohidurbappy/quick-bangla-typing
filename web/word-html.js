// Fonts in copied text. Only the font tells Bijoy text from English: both are
// the same characters. Word names it in the HTML that it puts on the clipboard
// beside the plain text.
//
// The page's security policy applies to documents parsed here as well. It
// ignores their styles, so these are read as text and worked out by hand. The
// document is only read, never shown.

const BLOCKS = 'address article blockquote body center div dd dl dt h1 h2 h3 h4 h5 h6 hr li ol p pre section table tr ul';
const BLOCK = new Set(BLOCKS.split(' '));
const BETWEEN_CELLS = new Set(['table', 'tbody', 'thead', 'tfoot', 'tr']);
/** Values that leave the choice to the element around it. */
const INHERITED = /^(inherit|unset|revert(-layer)?)$|^var\(/i;
/** Values of white-space that keep tabs and line breaks. */
const EXACT = /^(pre|pre-wrap|break-spaces)$/i;
const SKIP = new Set(['head', 'script', 'style', 'template', 'title', 'xml']);

/** All Bijoy fonts end in MJ, but those that end in OMJ are for Unicode. */
export const isBijoyFont = name => /MJ$/i.test(name) && !/OMJ$/i.test(name);

/**
 * The text of pasted HTML in stretches of Bijoy and of anything else.
 * @returns {{text: string, bijoy: boolean}[]|null} null if no text is in a Bijoy font
 */
export function readBijoy(html) {
  if (!/MJ/i.test(html)) return null;
  const doc = new DOMParser().parseFromString(html, 'text/html');
  const styled = fontsFromSheets(doc);
  const inline = new Map(); // Word repeats the same few styles over and over
  const runs = [];
  let length = 0;
  let cellAt = -1; // where the latest cell began, as its tab looks like one that was typed

  const add = (text, bijoy) => {
    length += text.length;
    const last = runs.at(-1);
    // Space belongs to no font.
    if (last && (last.bijoy === bijoy || !text.trim())) last.text += text;
    else runs.push({ text, bijoy });
  };
  const atLineStart = () => !runs.length || length === cellAt || runs.at(-1).text.endsWith('\n');
  const newLine = () => {
    if (!atLineStart()) add('\n', false);
  };
  const cut = () => {
    const last = runs.at(-1);
    last.text = last.text.slice(0, -1);
    if (!last.text) runs.pop();
    length--;
  };

  /** `exact` is for text in which tabs, line breaks and all spaces count. */
  const walk = (node, bijoy, exact) => {
    if (node.nodeType === Node.TEXT_NODE) {
      if (BETWEEN_CELLS.has(node.parentNode.localName)) return;
      let text = exact ? node.data : node.data.replace(/[ \t\r\n\f]+/g, ' ');
      if (!exact && text[0] === ' ' && (atLineStart() || runs.at(-1).text.endsWith(' '))) text = text.slice(1);
      if (text) add(text.replaceAll('\u00a0', ' '), bijoy);
      return;
    }
    const name = node.localName;
    // Below a table, Excel has a hidden row for the widths of the columns.
    const style = node.getAttribute?.('style') ?? '';
    if (!name || SKIP.has(name) || /display:\s*none/i.test(style)) return;
    if (name === 'br') return add('\n', false);
    // Word fills it with spaces, for programs that know no tabs.
    const tabs = style.match(/mso-tab-count:\s*([1-9]\d?)/i);
    if (tabs) return add('\t'.repeat(tabs[1]), bijoy);
    const cell = name === 'td' || name === 'th';
    if (cell && node.previousElementSibling) {
      add('\t', false);
      cellAt = length;
    }
    const before = length;
    const { fontFamily, whiteSpace } = ownStyle(style, inline);
    const font = firstFamily(fontFamily || (styled.get(node)?.font ?? node.getAttribute('face') ?? ''));
    const own = font && !INHERITED.test(font) ? isBijoyFont(font) : bijoy;
    const space = whiteSpace || (name === 'pre' ? 'pre' : 'inherit');
    const ownExact = INHERITED.test(space) ? exact : EXACT.test(space);
    const block = BLOCK.has(name);
    // The empty paragraph is a line of its own, so its end always counts.
    if (block) newLine();
    for (const child of node.childNodes) walk(child, own, ownExact);
    if (cell) {
      // Its paragraphs end lines, but the last of them only ends the cell.
      if (length > before && runs.at(-1).text.endsWith('\n')) cut();
    } else if (name === 'tr' || (name === 'p' && runs.length)) {
      add('\n', false); // even after an empty cell
    } else if (block) {
      newLine();
    }
  };
  walk(doc.body, false, false);

  if (!runs.some(run => run.bijoy && run.text.trim())) return null;
  if (runs.at(-1).text.endsWith('\n')) cut();
  return runs;
}

const firstFamily = fonts => fonts.split(',')[0].trim().replace(/^["']|["']$/g, '');

function rulesOf(css) {
  try {
    const sheet = new CSSStyleSheet();
    sheet.replaceSync(css);
    return [...sheet.cssRules];
  } catch {
    return []; // a browser too old for this: the text is then taken for plain
  }
}

function ownStyle(style, known) {
  if (!known.has(style)) {
    const { fontFamily, whiteSpace } = rulesOf(`x{${style}}`)[0]?.style ?? {};
    known.set(style, { fontFamily, whiteSpace });
  }
  return known.get(style);
}

/** @returns {Map<Element, {font: string, weight: number}>} */
function fontsFromSheets(doc) {
  const fonts = new Map();
  for (const { textContent } of doc.querySelectorAll('style')) {
    for (const { selectorText, style } of rulesOf(textContent.replace(/<!--|-->/g, ''))) {
      if (!selectorText || !style?.fontFamily) continue;
      for (const selector of selectorText.split(',')) {
        const weight = weigh(selector);
        for (const element of find(doc, selector)) {
          if (weight >= (fonts.get(element)?.weight ?? 0)) fonts.set(element, { font: style.fontFamily, weight });
        }
      }
    }
  }
  return fonts;
}

function find(doc, selector) {
  try {
    return doc.querySelectorAll(selector);
  } catch {
    return []; // cut at a comma inside brackets
  }
}

/** Near enough to how CSS ranks selectors: ids, then classes, then names. */
function weigh(selector) {
  const count = pattern => selector.match(pattern)?.length ?? 0;
  return count(/#/g) * 10_000 + count(/[.:[]/g) * 100 + count(/(^|[\s>+~])[a-z]/gi) + 1;
}

/** Word knows tabs by `mso-tab-count`, and others by the character, which HTML would take for a space. */
const TAB = '<span style="mso-tab-count:1;white-space:pre">\t</span>';

/**
 * HTML for the clipboard. Text that is not `foreign` gets the font.
 * @param {{text: string, foreign: boolean}[]} parts
 */
export function withFont(parts, font) {
  // HTML drops a space at the start of a line, and all but one of several.
  const text = parts.map(part => part.text).join('').replace(/(^|\t) | (?= )/gm, (_, before = '') => `${before}\u00a0`);
  const wrap = (piece, foreign) => {
    if (!piece || piece === '\n' || piece === '\t') return piece; // these stand between the pieces until the end
    const safe = piece.replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('>', '&gt;').replaceAll('\u00a0', '&nbsp;');
    return foreign ? `<span>${safe}</span>` : `<font face="${font}" style="font-family:${font}">${safe}</font>`;
  };
  let at = 0;
  const html = parts.map(({ text: { length }, foreign }) =>
    text.slice(at, at += length).split(/([\n\t])/).map(piece => wrap(piece, foreign)).join('')).join('');

  const rows = html.replace(/\n$/, '').split('\n').map(row => row.split('\t'));
  const [{ length: columns }] = rows;
  // Excel puts tabs into a single cell. If all lines begin with one, they are only indented.
  if (columns > 1 && rows.every(row => row.length === columns) && rows.some(row => row[0])) {
    return `<table>${rows.map(row => `<tr>${row.map(cell => `<td>${cell}</td>`).join('')}</tr>`).join('')}</table>`;
  }
  const lines = html.replaceAll('\t', TAB);
  if (!lines.includes('\n')) return lines;
  return lines.split('\n').map(line => `<p style="margin:0">${line || '&nbsp;'}</p>`).join('');
}
