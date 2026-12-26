// How long is a text? In characters as a reader sees them: ক্ষমা has two.

/** In every browser since 2024. */
const segmenter = globalThis.Intl?.Segmenter && new Intl.Segmenter('bn');

/** Before Unicode 18, অ্যা and এ্যা fall into two pieces, unlike ক্যা. */
const VOWEL_WITH_YA = /([\u0985\u098f])\u09cd\u09af/g;
const JOINED = /\u09cd\u200d?[\u0995-\u09b9\u09dc\u09dd\u09df\u09f0\u09f1]/g;
/** Drawn onto the character before it, or not at all. */
const NOT_ALONE = /[\p{M}\p{Cc}\p{Cf}]/gu;
const UNSEEN = /^[\p{Cc}\p{Cf}]+$/u;

/** Line breaks and invisible characters do not count. */
export function countCharacters(text, split = segmenter) {
  // Any sign that hangs on to the vowel does in place of ্য.
  const joined = text.replace(VOWEL_WITH_YA, '$1\u09be');
  if (!split) return [...joined.replace(JOINED, '').replace(NOT_ALONE, '')].length;
  let n = 0;
  for (const { segment } of split.segment(joined)) if (!UNSEEN.test(segment)) n++;
  return n;
}

export function countWords(text) {
  return text.match(/\S*[\p{L}\p{N}]\S*/gu)?.length ?? 0;
}
