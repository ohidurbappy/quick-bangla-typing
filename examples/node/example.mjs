// npm install github:ohidurbappy/bangla-keyboard
// node example.mjs
import { Bangla } from 'bangla-keyboard';

const bangla = await Bangla.load();

console.log(bangla.convert('ajke khub gorom poreche.'));
console.log(bangla.suggest('আমি তোমাকে ', 'bhalobashi', 3).map(s => s.text).join(', '));
console.log(bangla.predict('আমি তোমাকে ', 3).join(', '));

// The user prefers another spelling. Keep `exportLearned()` for the next time.
bangla.learn('', 'bhalobashi', 'ভালবাসি');
bangla.importLearned(bangla.exportLearned());
console.log(bangla.suggest('', 'bhalobashi', 1)[0].text);
