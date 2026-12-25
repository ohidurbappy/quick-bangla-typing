// Serves the app from a cache, so it opens instantly and works offline.
//
// VERSION and FILES (path -> SHA-256) are written by `cargo run -p xtask`. A
// version is installed completely, every file checked against its hash, or not
// at all. Files that did not change are taken over from the previous version.

// <generated>
const VERSION = '06eecd14e0af';
const FILES = {
  'assets/icons/icon-180.png': 'e61371cd4cb6697ce59795bb3550746fd971c6b525d812ba327f16fe6eab9c87',
  'assets/icons/icon-192.png': 'f5fbf0da8421ef11da8eaf4d67b9f400bc14bc00e3d532b0c66cd7215959aa39',
  'assets/icons/icon-32.png': 'b159601b2854973c5e31547a5b2fc973f0c5ca6d3d0a53aaa9df6c67c34f1499',
  'assets/icons/icon-512.png': '214f80bb67843caacdab21c17234f26c6ed5b5bb6531cd5755ce052086404af0',
  'assets/icons/icon-maskable-512.png': 'bf822ffead64448d7edd0434fe736a321762c5ded9632fc30fb9d0fc65026b57',
  'index.html': '40029e7b4e8b68fc095310c7c7c925eb787bb07f3a0dbbcbf0822fa378e73675',
  'manifest.json': 'ff95fca9c3d16343390937a8121286aebc7a10273f9258de5324d36a22b4b3ea',
  'model/bangla.model': '896ffc15c32b1ca9494d1ef28ef60562a1a98bb353e372c9b84f08105754189d',
  'web/app.css': '45577664ca17fd28cc097e6b327a27fda29fa8ec2e76549427dd927faf127f1e',
  'web/app.js': 'ec7398372854b56f24fe1f37a817486c303ee5f6317f4d613a27e03c9a16d1f9',
  'web/bangla.wasm': 'ef7cb0700dfe2636982cd7d49cb1260653677446b19cb7d376a69e0a4fa4c1f0',
  'web/caret.js': '6e7cdcb00bb42d088810ce08d281635fc146c5fbb2c143bbf24f1089a90e423c',
  'web/composer.js': '3d0565f43cf32368db5c5e4b5f7b774f146bff8230e4e517457bf45f5e029b36',
  'web/drafts.js': 'be060942e823b6fbdffaf1f6c9d1078ee8a37d6ade2274ccffeaaad3983cd092',
  'web/engine.js': 'b7ba412bc0b1b00d66c87d33d726e5c3d6f8d3af72a694685b1ed78d948f43fd',
  'web/help.js': '18bbf3d0e0e530123f3998c3100b2eb9d554fd8dc17d1802cbd1efcd550d2b3f',
  'web/i18n.js': '5a73b07a1040681bc95a697a4164fa24c97264270d0606d5703b2ffdf93c045c',
  'web/picker.js': 'afa529a316585e0a6f311fd14634d2a239aab2269e725d39f5bb92d6b57e625b',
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
