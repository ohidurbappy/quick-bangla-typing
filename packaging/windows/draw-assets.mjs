// Draws the pictures of the package and of the Store listing from the icons in
// assets/icons, with the Edge or Chrome that is installed. They are committed,
// so run this only after changing an icon: node packaging/windows/draw-assets.mjs
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { withBrowser } from '../browser.mjs';

const here = dirname(fileURLToPath(import.meta.url));
const root = join(here, '../..');
const icon = readFileSync(join(root, 'assets/icons/icon.svg'), 'utf8');
const small = readFileSync(join(root, 'assets/icons/icon-small.svg'), 'utf8');

const pictures = [];
/** The icon in the middle of nothing. `part` is how much of the height it takes. */
const draw = (file, width, height = width, part = 1) => {
  const size = Math.round(Math.min(width, height) * part);
  pictures.push({ file: join(here, 'Assets', file), width, height, size, art: size <= 48 ? small : icon });
};

for (const size of [16, 20, 24, 30, 32, 36, 40, 48, 60, 64, 72, 80, 96, 256]) {
  for (const form of ['', '_altform-unplated', '_altform-lightunplated']) draw(`AppList.targetsize-${size}${form}.png`, size);
}
for (const scale of [100, 125, 150, 200, 400]) {
  const px = n => Math.round(n * scale / 100);
  draw(`AppList.scale-${scale}.png`, px(44));
  draw(`StoreLogo.scale-${scale}.png`, px(50));
  draw(`SmallTile.scale-${scale}.png`, px(71), px(71), 0.66);
  draw(`MediumTile.scale-${scale}.png`, px(150), px(150), 0.5);
  draw(`WideTile.scale-${scale}.png`, px(310), px(150), 0.5);
  draw(`LargeTile.scale-${scale}.png`, px(310), px(310), 0.5);
}
pictures.push({ file: join(root, 'packaging/store/images/app-tile-300.png'), width: 300, height: 300, size: 300, art: icon });

await withBrowser(async take => {
  for (const { file, width, height, size, art } of pictures) {
    mkdirSync(dirname(file), { recursive: true });
    writeFileSync(file, await take(`<!DOCTYPE html><style>html,body{margin:0;overflow:hidden}
      svg{position:absolute;left:${(width - size) / 2}px;top:${(height - size) / 2}px;width:${size}px;height:${size}px}</style>${art}`, width, height));
  }
});
console.log(`${pictures.length} pictures`);
