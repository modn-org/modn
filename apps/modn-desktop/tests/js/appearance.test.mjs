import assert from 'node:assert/strict';
import test from 'node:test';
import { readFileSync } from 'node:fs';
import {
  applyAppearance,
  appearanceMode,
  resolvedTheme,
  watchSystemTheme,
} from '../../ui/js/appearance.js';

const boot = readFileSync(new URL('../../ui/js/appearance-boot.js', import.meta.url), 'utf8');

function runBoot({ resolved, matches = false }) {
  const document = { documentElement: { dataset: {} } };
  const window = {
    __MODN_THEME__: resolved,
    matchMedia: () => ({ matches }),
  };
  new Function('window', 'document', boot)(window, document);
  return document.documentElement.dataset.theme;
}

function fakeWindow({ mode, matches = false } = {}) {
  const listeners = [];
  const media = {
    matches,
    addEventListener(type, listener) {
      if (type === 'change') {
        listeners.push(listener);
      }
    },
    removeEventListener(type, listener) {
      const index = listeners.indexOf(listener);
      if (type === 'change' && index >= 0) {
        listeners.splice(index, 1);
      }
    },
  };
  const window = {
    __MODN_APPEARANCE__: mode,
    matchMedia: () => media,
    listeners,
    setDark(dark) {
      media.matches = dark;
      for (const listener of listeners) {
        listener();
      }
    },
  };
  return window;
}

test('the boot script applies the theme resolved by Rust', () => {
  assert.equal(runBoot({ resolved: 'dark' }), 'dark');
  assert.equal(runBoot({ resolved: 'light' }), 'light');
});

test('the boot script falls back to the media query', () => {
  assert.equal(runBoot({ resolved: undefined, matches: true }), 'dark');
  assert.equal(runBoot({ resolved: undefined, matches: false }), 'light');
});

test('the stored preference defaults to dark', () => {
  assert.equal(appearanceMode(), 'dark');
  globalThis.window = { __MODN_APPEARANCE__: 'light' };
  assert.equal(appearanceMode(), 'light');
  globalThis.window = { __MODN_APPEARANCE__: 'sepia' };
  assert.equal(appearanceMode(), 'dark');
  delete globalThis.window;
});

test('an explicit mode resolves to itself and system follows the media query', () => {
  globalThis.window = fakeWindow({ mode: 'system', matches: true });
  assert.equal(resolvedTheme('system'), 'dark');
  assert.equal(resolvedTheme('light'), 'light');
  assert.equal(resolvedTheme('dark'), 'dark');
  globalThis.window = fakeWindow({ mode: 'system', matches: false });
  assert.equal(resolvedTheme('system'), 'light');
  delete globalThis.window;
});

test('applying a mode updates the window globals and the document attribute', () => {
  globalThis.window = fakeWindow({ mode: 'system', matches: false });
  globalThis.document = { documentElement: { dataset: {} } };
  applyAppearance('dark');
  assert.equal(globalThis.window.__MODN_APPEARANCE__, 'dark');
  assert.equal(globalThis.window.__MODN_THEME__, 'dark');
  assert.equal(globalThis.document.documentElement.dataset.theme, 'dark');
  applyAppearance('system');
  assert.equal(globalThis.document.documentElement.dataset.theme, 'light');
  applyAppearance('sepia');
  assert.equal(globalThis.window.__MODN_APPEARANCE__, 'dark');
  assert.equal(globalThis.document.documentElement.dataset.theme, 'dark');
  delete globalThis.window;
  delete globalThis.document;
});

test('a system change updates the page only while system is chosen', () => {
  globalThis.window = fakeWindow({ mode: 'system', matches: false });
  globalThis.document = { documentElement: { dataset: { theme: 'light' } } };
  let changes = 0;
  const stop = watchSystemTheme(() => {
    changes += 1;
  });
  globalThis.window.setDark(true);
  assert.equal(changes, 1);
  assert.equal(globalThis.document.documentElement.dataset.theme, 'dark');

  globalThis.window.__MODN_APPEARANCE__ = 'light';
  globalThis.window.setDark(false);
  assert.equal(changes, 1);
  assert.equal(globalThis.document.documentElement.dataset.theme, 'dark');

  stop();
  assert.equal(globalThis.window.listeners.length, 0);
  delete globalThis.window;
  delete globalThis.document;
});
