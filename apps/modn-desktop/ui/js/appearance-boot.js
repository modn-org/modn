(function () {
  const resolved = window.__MODN_THEME__;
  const theme = resolved === 'dark' || resolved === 'light'
    ? resolved
    : (window.matchMedia && window.matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light');
  document.documentElement.dataset.theme = theme;
})();
