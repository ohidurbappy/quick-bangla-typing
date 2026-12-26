// Puts the pictures from the test `store_pictures` together for the Store:
//   node packaging/store/draw-listing.mjs <folder with the .bmp files>
// The windows and the popups are pictures of the program. Around them are a
// plain background, the frame of a window, and a text being written.
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { withBrowser } from '../browser.mjs';

const here = dirname(fileURLToPath(import.meta.url));
const from = process.argv[2];
if (!from) throw new Error('Which folder has the pictures?');
const to = join(here, 'images');
const url = (data, type) => `data:${type};base64,${data.toString('base64')}`;
const picture = name => url(readFileSync(join(from, `${name}.bmp`)), 'image/bmp');
const icon = readFileSync(join(here, '../../assets/icons/icon.svg'), 'utf8');
const smallIcon = url(readFileSync(join(here, '../../assets/icons/icon-small.svg')), 'image/svg+xml');

const page = (body, dark) => `<!DOCTYPE html><meta charset="utf-8"><style>
  * { box-sizing: border-box; margin: 0 }
  body { width: 1920px; height: 1080px; overflow: hidden; display: grid; place-items: center; font-family: 'Segoe UI Variable Text', 'Segoe UI';
    background: ${dark ? 'linear-gradient(150deg, #123a30, #0c1f1b 70%)' : 'linear-gradient(150deg, #cfe3da, #eef3ee 60%, #dfe9e4)'} }
  .window { border-radius: 12px; overflow: hidden; border: 1px solid ${dark ? '#4a4a4a' : '#b9c4bf'};
    box-shadow: 0 28px 70px #0b2a2140, 0 4px 14px #0b2a2126; background: ${dark ? '#1f1f1f' : '#f3f3f3'}; color: ${dark ? '#fff' : '#1b1b1b'} }
  .title { height: 48px; display: flex; align-items: center; gap: 14px; padding-left: 18px; font-size: 18px }
  .title img { width: 24px } .title svg { margin-left: auto; width: 207px; height: 48px; fill: none; stroke: currentColor; stroke-width: 1.4 }
  .window > img { display: block }
  .text { position: relative; width: 1380px; height: 800px; padding: 56px 72px; background: ${dark ? '#272727' : '#fff'};
    font: 40px/1.75 'Nirmala UI' }
  .roman { font-family: 'Segoe UI Variable Text', 'Segoe UI'; position: relative; white-space: nowrap }
  .roman::after { content: ''; position: absolute; right: -4px; top: 6px; bottom: 2px; width: 2px; background: currentColor }
  .popup { position: absolute; left: -24px; top: calc(100% + 8px); border-radius: 12px; box-shadow: 0 10px 28px #0004, 0 0 0 1px ${dark ? '#4a4a4a' : '#cfcfcf'} }
</style>${body}`;
const buttons = '<svg viewBox="0 0 207 48"><path d="M27 24.5h15M96.500 17.500h14v14h-14zM166 17l14 14M180 17l-14 14"/></svg>';
const own = name => `<div class="window"><div class="title"><img src="${smallIcon}">Bangla tools${buttons}</div><img src="${picture(name)}"></div>`;
const other = (title, text) => `<div class="window"><div class="title">${title}${buttons}</div><div class="text">${text}</div></div>`;
const typing = (roman, popup) => `<span class="roman">${roman}<img class="popup" src="${picture(popup)}"></span>`;

const all = {
  '1-typing.png': page(other('Letter', `<p>প্রিয় মা,</p><p>আমি তোমাকে ${typing('bhalobashi', 'popup-letter-light')}</p>`)),
  '2-banglish.png': page(own('banglish')),
  '3-dark.png': page(other('Message', `<p>তুমি ${typing('kemon', 'popup-message-dark')}</p>`, true), true),
  '4-bijoy.png': page(own('bijoy')),
  '5-fix.png': page(own('fix')),
  '6-numbers.png': page(own('numbers')),
};
mkdirSync(to, { recursive: true });
await withBrowser(async take => {
  for (const [name, html] of Object.entries(all)) writeFileSync(join(to, name), await take(html, 1920, 1080));
  // For the places where the Store shows a picture instead of the icon.
  const art = (width, height) => `<!DOCTYPE html><style>body{margin:0;height:${height}px;display:grid;place-items:center;
    background:linear-gradient(150deg,#cfe3da,#eef3ee 60%,#dfe9e4)}svg{width:${Math.min(width, height) * 0.5}px;margin-bottom:${height * 0.12}px}</style>${icon}`;
  for (const [name, width, height] of [['box-art-1080', 1080, 1080], ['poster-art-720x1080', 720, 1080]]) {
    writeFileSync(join(to, `${name}.png`), await take(art(width, height), width, height));
  }
});
