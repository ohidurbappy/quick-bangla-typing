// Toasts and dialogs.

import { icon } from './picker.js';
import { t } from './i18n.js';

const byId = id => document.getElementById(id);
const LINGER = 4000;
const LINGER_WITH_ACTION = 9000;

/**
 * Show a short message. A second one with the same `name` replaces the first.
 * @param {{name?: string, label?: string, action?: () => void, sticky?: boolean}} options
 */
export function toast(text, { name = '', label, action, sticky = false } = {}) {
  const box = document.createElement('div');
  box.className = 'toast';
  box.dataset.name = name;
  box.append(Object.assign(document.createElement('span'), { textContent: text }));
  if (action) {
    const button = Object.assign(document.createElement('button'), { className: 'text-button', textContent: label });
    button.addEventListener('click', () => {
      box.remove();
      action();
    });
    box.append(button);
  }
  if (sticky) {
    const close = Object.assign(document.createElement('button'), { className: 'icon-button', title: t('close') });
    close.setAttribute('aria-label', t('close'));
    close.append(icon('i-close'));
    close.addEventListener('click', () => box.remove());
    box.append(close);
  } else {
    const leave = () => (box.matches(':hover, :focus-within') ? setTimeout(leave, 1000) : box.remove());
    setTimeout(leave, action ? LINGER_WITH_ACTION : LINGER);
  }
  for (const old of byId('toasts').children) if (old.dataset.name === name) old.remove();
  byId('toasts').append(box);
}

export function setUpDialogs() {
  for (const dialog of document.querySelectorAll('dialog')) {
    dialog.addEventListener('click', e => {
      if (e.target === dialog || e.target.closest('[data-close]')) dialog.close();
    });
  }
}

/** Resolves to true if the user agrees. */
export function confirm(question, yes) {
  const dialog = byId('confirm');
  const button = byId('confirm-yes');
  byId('confirm-text').textContent = question;
  button.textContent = yes;
  return new Promise(resolve => {
    button.onclick = () => dialog.close('yes');
    dialog.returnValue = '';
    dialog.addEventListener('close', () => resolve(dialog.returnValue === 'yes'), { once: true });
    dialog.showModal();
  });
}

export function saveFile(name, content, type) {
  const url = URL.createObjectURL(new Blob([content], { type }));
  Object.assign(document.createElement('a'), { href: url, download: name }).click();
  setTimeout(() => URL.revokeObjectURL(url), 10_000);
}
