// Gets the page of tools going where the service worker is older than the page.
//
// The release before this page answers for the modules it knows, from its cache,
// while the page itself and the modules it does not know come from the network.
// They do not fit together, so tools.js does not start, and nothing here may
// depend on them. The new worker has everything, and waits to be let in.

/** How long to wait before offering to load the page again. */
const PATIENCE = 5000;
/** How long after loading the page the old worker is at rest. */
const REST = 300;

const workers = navigator.serviceWorker;
const oldWorker = workers?.controller;

// Modules run before this event, and tools.js then sets `toolsStarted`.
addEventListener('DOMContentLoaded', () => {
  if (window.toolsStarted) return;
  const problem = document.getElementById('load-problem');
  const [message, button] = problem.children;
  let state = 'updating';
  let i18n = null;
  let patient = true;

  const show = next => {
    state = next;
    if (i18n) {
      message.dataset.t = state;
      let lang = null;
      try {
        lang = JSON.parse(localStorage.getItem('bangla-keyboard.settings'))?.lang;
      } catch { /* no storage, or damaged */ }
      i18n.translate(lang ?? i18n.defaultLanguage());
    }
    const updating = state === 'updating';
    message.hidden = updating && !i18n; // it says that loading failed until the text can be changed
    button.hidden = updating && patient;
    problem.hidden = message.hidden && button.hidden;
  };
  const failed = () => show('toolFailedToLoad');
  button.addEventListener('click', () => location.reload());

  show(state);
  // The old worker does not know its file by this name, so it lets the server answer.
  import('./%6918n.js').then(module => {
    i18n = module;
    show(state);
  }, () => {}); // the English in the page has to do

  // If the browser puts the new worker off after all, loading the page again helps. That is up to
  // the user, so that it cannot go on for ever.
  setTimeout(() => {
    patient = false;
    show(state);
  }, PATIENCE);

  update(failed).catch(failed); // offline, or no worker at all
});

/** Let the newest worker take over at once. Pages of other tabs go on as they are, and offer to reload. */
async function update(failed) {
  // Only a worker that has just taken over leads to a reload, so this cannot go on for ever.
  if (workers?.controller !== oldWorker) return location.reload();
  if (!oldWorker) return failed();
  workers.addEventListener('controllerchange', () => location.reload(), { once: true });

  // If the old worker is still busy with files of this page, the browser may put this off for half a minute.
  const activate = async fresh => {
    if (document.readyState !== 'complete') await new Promise(resolve => addEventListener('load', resolve, { once: true }));
    setTimeout(() => fresh.postMessage('activate'), REST);
  };
  const registration = await workers.getRegistration();

  /** Nothing is lost while there is another worker, be it one that is just taking over. */
  const giveUp = gone => {
    const { installing, waiting, active } = registration;
    if ((!installing || installing === gone) && !waiting && active === oldWorker) failed();
  };
  const watch = fresh => fresh?.addEventListener('statechange', () => {
    if (fresh.state === 'installed') activate(fresh);
    else if (fresh.state === 'redundant') giveUp(fresh);
  });
  registration.addEventListener('updatefound', () => watch(registration.installing));
  watch(registration.installing);
  // Meanwhile one that is newer still may take its place, so that is watched as well.
  if (registration.waiting) return activate(registration.waiting);
  await registration.update().catch(() => {}); // offline
  giveUp();
}
