// Runs before first paint (hence not a module), so the page never flashes the
// wrong theme. app.js calls `applyTheme` when the setting changes.
{
  const dark = matchMedia('(prefers-color-scheme: dark)');
  let choice = 'system';
  try {
    choice = JSON.parse(localStorage.getItem('bangla-keyboard.settings'))?.theme ?? 'system';
  } catch { /* no storage, or damaged: the system theme will do */ }

  const show = () => {
    const theme = choice === 'system' ? (dark.matches ? 'dark' : 'light') : choice;
    document.documentElement.dataset.theme = theme;
    document.querySelector('meta[name="theme-color"]').content = theme === 'dark' ? '#171614' : '#fbfaf7';
  };
  dark.addEventListener('change', show);
  window.applyTheme = theme => {
    choice = theme;
    show();
  };
  show();
}
