import { t } from './i18n.js';

const KEYS = [
  [['Space'], 'keySpace'],
  [['1', '–', '7'], 'keyDigits'],
  [['↑', '↓'], 'keyArrows'],
  [['Tab'], 'keyTab'],
  [['Esc'], 'keyEsc'],
  [['Backspace'], 'keyBackspace'],
  [['Ctrl', '+', 'Space'], 'keyToggle'],
  [['Shift', '+', 'Delete'], 'keyForget'],
  [['.'], 'keyDot'],
];

// The fixed scheme of crates/bangla-core/src/rules.rs.
const LETTERS = [
  'o অ, a আ, i ই, I ঈ, u উ, U ঊ, rri ঋ, e এ, OI ঐ, O ও, OU ঔ',
  'k ক, kh খ, g গ, gh ঘ, Ng ঙ, c চ, ch ছ, j জ, jh ঝ, NG ঞ',
  'T ট, Th ঠ, D ড, Dh ঢ, N ণ, t ত, th থ, d দ, dh ধ, n ন',
  'p প, f ফ, b ব, bh ভ, m ম, z য, r র, l ল, sh শ, Sh ষ, s স',
  'h হ, R ড়, Rh ঢ়, y য়, t`` ৎ, ng ং, ^ ঁ, rr র্, kkh ক্ষ, gg জ্ঞ',
];

export function fillHelp(keys, letters) {
  keys.replaceChildren(...KEYS.flatMap(([caps, meaning]) => {
    const term = document.createElement('dt');
    term.append(...caps.map(cap => (/^[–+]$/.test(cap) ? cap : Object.assign(document.createElement('kbd'), { textContent: cap }))));
    return [term, Object.assign(document.createElement('dd'), { textContent: t(meaning) })];
  }));
  letters.replaceChildren(...LETTERS.map(group => {
    const row = document.createElement('p');
    row.append(...group.split(', ').map(pair => {
      const [roman, bangla] = pair.split(' ');
      const cell = document.createElement('span');
      cell.append(
        Object.assign(document.createElement('b'), { textContent: bangla, lang: 'bn' }),
        Object.assign(document.createElement('code'), { textContent: roman }),
      );
      return cell;
    }));
    return row;
  }));
}
