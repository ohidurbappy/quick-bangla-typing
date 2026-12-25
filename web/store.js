// localStorage that never throws. Where the browser forbids it, values live in
// memory for as long as the page does and `persistent` is false.

const PREFIX = 'bangla-keyboard.';

function open() {
  try {
    const key = PREFIX + 'probe';
    localStorage.setItem(key, '');
    localStorage.removeItem(key);
    return localStorage;
  } catch (error) {
    // A full disk still lets us read, overwrite and delete.
    if (error.name === 'QuotaExceededError' && localStorage.length > 0) return localStorage;
    return null;
  }
}

const disk = open();
const memory = new Map();

export const persistent = disk !== null;

export function get(key) {
  return disk ? disk.getItem(PREFIX + key) : memory.get(key) ?? null;
}

/** False if the value could not be kept (storage full). */
export function set(key, value) {
  if (!disk) {
    memory.set(key, value);
    return true;
  }
  try {
    disk.setItem(PREFIX + key, value);
    return true;
  } catch {
    return false;
  }
}

export function remove(key) {
  if (disk) disk.removeItem(PREFIX + key);
  else memory.delete(key);
}

export function keys(prefix) {
  const all = disk ? Object.keys(disk).filter(k => k.startsWith(PREFIX)).map(k => k.slice(PREFIX.length)) : [...memory.keys()];
  return all.filter(k => k.startsWith(prefix));
}

export function getJson(key) {
  try {
    return JSON.parse(get(key));
  } catch {
    return null;
  }
}

/** A key written by the app this one replaced, outside our prefix. */
export function getForeign(key) {
  return disk?.getItem(key) ?? null;
}

/** Calls back with (key, value) when another tab writes; value is null if it was removed. */
export function onForeignChange(callback) {
  addEventListener('storage', e => {
    if (e.key?.startsWith(PREFIX)) callback(e.key.slice(PREFIX.length), e.newValue);
  });
}
