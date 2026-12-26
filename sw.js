// Serves the app from a cache, so it opens instantly and works offline.
//
// VERSION and FILES (path -> SHA-256) are written by `cargo run -p xtask`. A
// version is installed completely, every file checked against its hash, or not
// at all. Files that did not change are taken over from the previous version.

// <generated>
const VERSION = '0581495e3dcc';
const FILES = {
  'assets/icons/app-192.png': '884d4c2b501d73e11d03f087b8fde4f8ccc69add12bf4b503965c4336b87522b',
  'assets/icons/app-512.png': '390b9108d8640d0fb1add4c3bf2a1251e4b340341582c255c415e9d7a8fde6d6',
  'assets/icons/app-apple-180.png': '6098c0548fe1cb70523a4e5df088f13acc7430a29b5db69620f68e4daa5fcc45',
  'assets/icons/app-maskable-192.png': '35adb7cf9a48b40ad29e5d57c17af8ad8e63fd8fc02ac4748b9d6530b1bac62b',
  'assets/icons/app-maskable-512.png': '0d6b1fced56f22878a6a5d1cfef0c4364db8c39bb89658fb0960bda8dd36f3a2',
  'assets/icons/app-monochrome-512.png': 'dad9ea9e241f27ff3d0736be522e9d03986aaf86b7a3c393aabf52510bb5d2e0',
  'assets/icons/icon-32.png': 'd05b0ce96eabccfd048723e9b3bf50bff3af3d84a57d08dab9a36155f3e85d4c',
  'assets/icons/icon-small.svg': 'eab89c49a9e9c44f3c0d2ca0fecb439edd3202a24769652854efa3cf313fb214',
  'index.html': '894432c877fa0ef9aff123b28c404c3ff4c9580732c666a77adf5a4fbb87c97e',
  'manifest.json': '2deed5158bde6a33d95725e3feba5ffab4abac1b201734424c3eab5f9e729655',
  'model/bangla.model': '896ffc15c32b1ca9494d1ef28ef60562a1a98bb353e372c9b84f08105754189d',
  'web/app.css': 'd61408fe84a5646665053bc49e7afd14df4b385d3087305f73bcfdcf1f2a698f',
  'web/app.js': 'd4c6c15d248f6d7644506a29dba42781c414d677e91b0154b69cd3a54d961e0f',
  'web/attach.js': 'b68723f70c80deaf4e50d98c07b08a65af15308803e13032726fc7e74c1d576e',
  'web/bangla.js': 'e7fdec1b9ddaf61c15efae67537fdba4393361829034a7634c7a4b4e06087394',
  'web/bangla.wasm': '6714754dc8d660f8dc8c06d82f6db092d8e0844d7f5085f8bb45212fc5aa6de2',
  'web/bijoy.js': 'e9bc6341287202580677cd3031c22070b4f84bd8f90b516d80c34b45ac3de2a5',
  'web/caret.js': '6e7cdcb00bb42d088810ce08d281635fc146c5fbb2c143bbf24f1089a90e423c',
  'web/composer.js': 'ce171629794599485c6e8450e3d815b42cf232a7a20d6f956452b86a678eb518',
  'web/count.js': 'c9b68a2c08f69588d99f2c037cbec44a0ff4ec8d4a9ec952ba1b3f3497c21223',
  'web/dates.js': 'd857e7ccbe938b87ecc1a9b36e977fbb3808165676b7852e7c215cc9552884e5',
  'web/drafts.js': 'be060942e823b6fbdffaf1f6c9d1078ee8a37d6ade2274ccffeaaad3983cd092',
  'web/editor-tools.js': 'f268cd574fd8bd0fe02eb6df03e514fd777ba50184ad9671c521bf5f7293f227',
  'web/help.js': '18bbf3d0e0e530123f3998c3100b2eb9d554fd8dc17d1802cbd1efcd550d2b3f',
  'web/i18n.js': '91fe78776ef19d8a54469ac4ca33540de1379d3612b343ff401d9f77376e51b6',
  'web/picker.js': '566ff1535cf359d7944d24c85342101c73b74211287c9eba7c8f75c73a918670',
  'web/prose.js': 'fbe290c0b54459a16f3dbe84e31c8ff5e50910bfb3de61dd71c6df9f4b60850c',
  'web/recover.js': '8afd9f3fc26222712aa9a1fbfeba30dc914bcfac3d5cd61e8582f1d71a9618c4',
  'web/store.js': 'c153cf8964081e6ff468ac480a1e40416282c6305223d6c04d3e0dc1aaa559ef',
  'web/theme.js': '9df2dfaeee0d4c606ed86b2d0c242c98512eed0939c8c068efc6168e768a7c41',
  'web/tools.css': '94e978bcc41f22e52ab5121f0f685df0565651a038279b09c23c9f55eb1bc9d8',
  'web/tools.html': '265e9a032b899b74cbc5701875361209e7fdc4cf031479742e6f53de387cbe80',
  'web/tools.js': 'd3454c2126cad6a2ba1900cf099fd95d416d171f5e7ed3d88550ef91c54b481c',
  'web/ui.js': 'f48581c11bfbb4de8333293baf265c55572367fd054c54a93332e9cac9615c79',
  'web/updates.js': '7a9d08710614a83553393b707ab2d1b2b32c1d0618e014efb3dc6740fcdde9df',
  'web/word-html.js': '62de722646f0037a3374b84896394a84f0a0b6781f41f8fed83eb01cd807dab3',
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
