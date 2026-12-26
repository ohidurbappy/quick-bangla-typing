// Offline support, and new versions: they are fetched in the background and
// wait until the user asks for them.

const CHECK_EVERY = 60 * 60 * 1000;

/** `offer(apply)` is called whenever a newer version is there for the taking. */
export async function keepUpToDate(offer) {
  const worker = navigator.serviceWorker;
  if (!worker) return;
  let registration;
  try {
    registration = await worker.register(new URL('../sw.js', import.meta.url), { updateViaCache: 'none' });
  } catch {
    return; // private mode or an unusual host: the app works, just not offline
  }

  let controlled = Boolean(worker.controller);
  let accepted = false;
  worker.addEventListener('controllerchange', () => {
    if (accepted) location.reload();
    else if (controlled) offer(() => location.reload()); // accepted in another tab
    controlled = true;
  });

  const offerWaiting = () => {
    const { waiting } = registration;
    if (!waiting || !controlled) return;
    offer(() => {
      accepted = true;
      waiting.postMessage('activate');
    });
  };
  const watch = fresh => fresh?.addEventListener('statechange', () => {
    if (fresh.state === 'installed') offerWaiting();
  });
  registration.addEventListener('updatefound', () => watch(registration.installing));
  watch(registration.installing);
  offerWaiting();

  let checked = Date.now();
  document.addEventListener('visibilitychange', () => {
    if (document.hidden || Date.now() - checked < CHECK_EVERY) return;
    checked = Date.now();
    registration.update().catch(() => {}); // offline
  });
}
