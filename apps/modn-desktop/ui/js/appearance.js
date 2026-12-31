const MODES = ['system', 'light', 'dark'];
const listeners = new Set();

function host() {
  return typeof window === 'undefined' ? null : window;
}

function systemTheme() {
  const media = host()?.matchMedia?.('(prefers-color-scheme: dark)');
  return media?.matches ? 'dark' : 'light';
}

export function appearanceMode() {
  const mode = host()?.__MODN_APPEARANCE__;
  return MODES.includes(mode) ? mode : 'dark';
}

export function resolvedTheme(mode) {
  if (mode === 'light' || mode === 'dark') {
    return mode;
  }
  return systemTheme();
}

export function applyAppearance(mode) {
  const next = MODES.includes(mode) ? mode : 'dark';
  const theme = resolvedTheme(next);
  const win = host();
  if (win) {
    win.__MODN_APPEARANCE__ = next;
    win.__MODN_THEME__ = theme;
  }
  if (typeof document !== 'undefined' && document.documentElement) {
    document.documentElement.dataset.theme = theme;
  }
  for (const listener of [...listeners]) {
    listener(next);
  }
}

export function onAppearanceChange(listener) {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

export function watchSystemTheme(onChange) {
  const win = host();
  if (!win || typeof win.matchMedia !== 'function') {
    return () => {};
  }
  const media = win.matchMedia('(prefers-color-scheme: dark)');
  const listener = () => {
    if (appearanceMode() !== 'system') {
      return;
    }
    applyAppearance('system');
    onChange?.();
  };
  media.addEventListener('change', listener);
  return () => media.removeEventListener('change', listener);
}
