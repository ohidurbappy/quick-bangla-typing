// Serves the app from a cache, so it opens instantly and works offline.
//
// VERSION and FILES (path -> SHA-256) are written by `cargo run -p xtask`. A
// version is installed completely, every file checked against its hash, or not
// at all. Files that did not change are taken over from the previous version.

// <generated>
const VERSION = '19e3d24aed5b';
const FILES = {
  'assets/icons/app-192.png': '884d4c2b501d73e11d03f087b8fde4f8ccc69add12bf4b503965c4336b87522b',
  'assets/icons/app-512.png': '390b9108d8640d0fb1add4c3bf2a1251e4b340341582c255c415e9d7a8fde6d6',
  'assets/icons/app-apple-180.png': '6098c0548fe1cb70523a4e5df088f13acc7430a29b5db69620f68e4daa5fcc45',
  'assets/icons/app-maskable-192.png': '35adb7cf9a48b40ad29e5d57c17af8ad8e63fd8fc02ac4748b9d6530b1bac62b',
  'assets/icons/app-maskable-512.png': '0d6b1fced56f22878a6a5d1cfef0c4364db8c39bb89658fb0960bda8dd36f3a2',
  'assets/icons/app-monochrome-512.png': 'dad9ea9e241f27ff3d0736be522e9d03986aaf86b7a3c393aabf52510bb5d2e0',
  'assets/icons/icon-32.png': 'd05b0ce96eabccfd048723e9b3bf50bff3af3d84a57d08dab9a36155f3e85d4c',
  'assets/icons/icon-small.svg': 'eab89c49a9e9c44f3c0d2ca0fecb439edd3202a24769652854efa3cf313fb214',
  'index.html': 'e1d85a8728755d1a2fe6e08cc88f66188b779d63a6412690d8b1c7e203c47e48',
  'manifest.json': '2deed5158bde6a33d95725e3feba5ffab4abac1b201734424c3eab5f9e729655',
  'model/bangla.model': '896ffc15c32b1ca9494d1ef28ef60562a1a98bb353e372c9b84f08105754189d',
  'web/app.css': '45577664ca17fd28cc097e6b327a27fda29fa8ec2e76549427dd927faf127f1e',
  'web/app.js': 'c2dfcce2325886c8958664ef1db08aab51b4d279d4a8a4b5abf97de20492c7f6',
  'web/attach.js': 'b68723f70c80deaf4e50d98c07b08a65af15308803e13032726fc7e74c1d576e',
  'web/bangla.js': 'a7e05a47aa85beb74946fd5f108fcee205429e2436949fa545a0ecec304d7608',
  'web/bangla.wasm': '318d2fc37e8c4e7d94dedd1bd09a7833909a6cdde4531937acab5d8ac2eedcce',
  'web/caret.js': '6e7cdcb00bb42d088810ce08d281635fc146c5fbb2c143bbf24f1089a90e423c',
  'web/composer.js': '7a91864f5a736a119ce0232a1ddab5707fdc55d34252a67d4ed506bae88ee4d9',
  'web/drafts.js': 'be060942e823b6fbdffaf1f6c9d1078ee8a37d6ade2274ccffeaaad3983cd092',
  'web/help.js': '18bbf3d0e0e530123f3998c3100b2eb9d554fd8dc17d1802cbd1efcd550d2b3f',
  'web/i18n.js': '5a73b07a1040681bc95a697a4164fa24c97264270d0606d5703b2ffdf93c045c',
  'web/picker.js': '566ff1535cf359d7944d24c85342101c73b74211287c9eba7c8f75c73a918670',
  'web/store.js': 'c153cf8964081e6ff468ac480a1e40416282c6305223d6c04d3e0dc1aaa559ef',
  'web/theme.js': '9df2dfaeee0d4c606ed86b2d0c242c98512eed0939c8c068efc6168e768a7c41',
  'web/ui.js': '014d5defede0fee364043db3557e7cdccf8ecccc6842ce750df46424acb07598',
  'web/updates.js': '5e97c835d5dd6024525e6e1a2181574d540d1e713d5bce197cacbd95d10e343f',
};
// </generated>

const PREFIX = 'bangla-keyboard-';
const CACHE = PREFIX + VERSION;
const PREVIOUS_APP = 'bangla-type-cache-v1';

self.addEventListener('install', event => event.waitUntil(install()));
self.addEventListener('activate', event => event.waitUntil(activate()));
self.addEventListener('message', event => {
  if (event.data === 'activate') self.skipWaiting();
});

self.addEventListener('fetch', event => {
  const path = pathOf(event.request);
  if (path) event.respondWith(respond(path, event.request));
});

/** The precached file a request is for, if any. */
function pathOf({ method, url }) {
  const scope = self.registration.scope;
  if (method !== 'GET' || !url.startsWith(scope)) return null;
  const path = url.slice(scope.length).replace(/[?#].*/, '') || 'index.html';
  return Object.hasOwn(FILES, path) ? path : null;
}

async function respond(path, request) {
  const cache = await caches.open(CACHE);
  return (await cache.match(path)) ?? fetch(request);
}

async function install() {
  const names = await caches.keys();
  const older = names.filter(name => name.startsWith(PREFIX));
  const cache = await caches.open(CACHE);
  await Promise.all(Object.entries(FILES).map(async ([path, hash]) => {
    for (const name of older) {
      if (await keep(cache, path, hash, await (await caches.open(name)).match(path))) return;
    }
    // Revalidate, so the browser's own cache cannot slip in an old file.
    if (await keep(cache, path, hash, await fetch(path, { cache: 'no-cache' }))) return;
    throw new Error(`${path} is not the version this release was built with`);
  }));
  // The app this one replaced cannot offer an update, so do not wait for it.
  if (names.includes(PREVIOUS_APP)) self.skipWaiting();
}

/** Store `response` if its content is what we expect. */
async function keep(cache, path, hash, response) {
  if (!response?.ok) return false;
  const body = await response.arrayBuffer();
  const digest = new Uint8Array(await crypto.subtle.digest('SHA-256', body));
  if (digest.reduce((hex, byte) => hex + byte.toString(16).padStart(2, '0'), '') !== hash) return false;
  // A fresh response, because one that was redirected may not answer a navigation.
  const type = response.headers.get('Content-Type') ?? 'application/octet-stream';
  await cache.put(path, new Response(body, { headers: { 'Content-Type': type } }));
  return true;
}

async function activate() {
  const names = await caches.keys();
  const stale = names.filter(name => name === PREVIOUS_APP || (name.startsWith(PREFIX) && name !== CACHE));
  await Promise.all(stale.map(name => caches.delete(name)));
  await self.clients.claim();
}
