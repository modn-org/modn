import assert from 'node:assert/strict';
import test from 'node:test';
import {
  clearTheme,
  loadThemeForGame,
  resetAndApply,
  resetNoticeMemory,
  selectAndApply,
  selectNoneAndApply,
} from '../../ui/js/theme/controller.js';

const BASE = 'http://modn-theme.localhost/';

function answer(overrides = {}) {
  return {
    game: 'fixture',
    asset_base: BASE,
    theme: {
      id: 'night-city',
      name: 'Night City',
      source: { kind: 'official', bucket: 'main', label: 'main bucket' },
      variant: 'neon',
      css: '.modn-app{}',
      variant_css: null,
    },
    fallback: null,
    diagnostics: [],
    ...overrides,
  };
}

function applyStub(result = { applied: true, name: 'Night City', source: { label: 'main bucket' }, variant: 'neon' }) {
  const calls = [];
  const apply = (resolved) => {
    calls.push(resolved);
    return result;
  };
  apply.calls = calls;
  return apply;
}

test('a selection that finishes after navigation applies and resolves nothing', async () => {
  resetNoticeMemory();
  let settleSelect;
  const resolvedGames = [];
  const apply = applyStub();
  const api = {
    selectTheme: () =>
      new Promise((resolve) => {
        settleSelect = resolve;
      }),
    resolveTheme: async (game) => {
      resolvedGames.push(game);
      return answer({ game });
    },
  };
  const deps = { api, applyTheme: apply, toast: () => {} };
  await loadThemeForGame('first', deps);
  resolvedGames.length = 0;
  const pending = selectAndApply('first', 'night-city', 'neon', deps);
  await loadThemeForGame('second', deps);
  settleSelect({ selected: { game: 'first' } });
  const result = await pending;
  assert.equal(result.stale, true);
  assert.deepEqual(resolvedGames, ['second']);
  assert.equal(apply.calls.length, 2);
});

test('a reset that finishes after navigation applies and resolves nothing', async () => {
  resetNoticeMemory();
  let settleReset;
  const resolvedGames = [];
  const apply = applyStub();
  const api = {
    resetTheme: () =>
      new Promise((resolve) => {
        settleReset = resolve;
      }),
    resolveTheme: async (game) => {
      resolvedGames.push(game);
      return answer({ game });
    },
  };
  const deps = { api, applyTheme: apply, toast: () => {} };
  await loadThemeForGame('first', deps);
  resolvedGames.length = 0;
  const pending = resetAndApply('first', deps);
  await loadThemeForGame('second', deps);
  settleReset({ reset: ['first'] });
  const result = await pending;
  assert.equal(result.stale, true);
  assert.deepEqual(resolvedGames, ['second']);
  assert.equal(apply.calls.length, 2);
});

test('a none selection that finishes after navigation applies and resolves nothing', async () => {
  resetNoticeMemory();
  let settleSelect;
  const resolvedGames = [];
  const apply = applyStub();
  const api = {
    selectTheme: () =>
      new Promise((resolve) => {
        settleSelect = resolve;
      }),
    resolveTheme: async (game) => {
      resolvedGames.push(game);
      return answer({ game });
    },
  };
  const deps = { api, applyTheme: apply, toast: () => {} };
  await loadThemeForGame('first', deps);
  resolvedGames.length = 0;
  const pending = selectNoneAndApply('first', deps);
  await loadThemeForGame('second', deps);
  settleSelect({ selected: { game: 'first', theme: null } });
  const result = await pending;
  assert.equal(result.stale, true);
  assert.deepEqual(resolvedGames, ['second']);
  assert.equal(apply.calls.length, 2);
});


test('a selection queued before navigation is dropped after returning to the same game', async () => {
  resetNoticeMemory();
  let settleFirst;
  const selected = [];
  const resolvedGames = [];
  const api = {
    selectTheme: (game, theme) => {
      selected.push([game, theme]);
      if (theme === 'night-city') {
        return new Promise((resolve) => {
          settleFirst = resolve;
        });
      }
      return Promise.resolve({ selected: { game, theme } });
    },
    resolveTheme: async (game) => {
      resolvedGames.push(game);
      return answer({ game });
    },
  };
  const deps = { api, applyTheme: applyStub(), toast: () => {} };
  await loadThemeForGame('first', deps);
  const useTheme = selectAndApply('first', 'night-city', null, deps);
  const useDefault = selectNoneAndApply('first', deps);
  await loadThemeForGame('second', deps);
  await loadThemeForGame('first', deps);
  resolvedGames.length = 0;
  settleFirst({ selected: { game: 'first', theme: 'night-city' } });
  const results = await Promise.all([useTheme, useDefault]);
  assert.deepEqual(results.map((result) => result.stale), [true, true]);
  assert.deepEqual(selected, [['first', 'night-city']]);
  assert.deepEqual(resolvedGames, []);
});

test('a selection queued before clearTheme is dropped after the game loads again', async () => {
  resetNoticeMemory();
  let settleFirst;
  const selected = [];
  const api = {
    selectTheme: (game, theme) => {
      selected.push([game, theme]);
      if (theme === 'night-city') {
        return new Promise((resolve) => {
          settleFirst = resolve;
        });
      }
      return Promise.resolve({ selected: { game, theme } });
    },
    resolveTheme: async (game) => answer({ game }),
  };
  const deps = { api, applyTheme: applyStub(), toast: () => {} };
  await loadThemeForGame('first', deps);
  const useTheme = selectAndApply('first', 'night-city', null, deps);
  const useDefault = selectNoneAndApply('first', deps);
  clearTheme({ applyTheme: () => ({ applied: false, error: null }) });
  await loadThemeForGame('first', deps);
  settleFirst({ selected: { game: 'first', theme: 'night-city' } });
  const results = await Promise.all([useTheme, useDefault]);
  assert.deepEqual(results.map((result) => result.stale), [true, true]);
  assert.deepEqual(selected, [['first', 'night-city']]);
});

test('two selections queued in one game visit both run', async () => {
  resetNoticeMemory();
  const selected = [];
  const api = {
    selectTheme: async (game, theme) => {
      selected.push([game, theme]);
      return { selected: { game, theme } };
    },
    resolveTheme: async (game) => answer({ game }),
  };
  const deps = { api, applyTheme: applyStub(), toast: () => {} };
  await loadThemeForGame('visit', deps);
  const results = await Promise.all([
    selectAndApply('visit', 'night-city', 'neon', deps),
    selectNoneAndApply('visit', deps),
  ]);
  assert.deepEqual(selected, [
    ['visit', 'night-city'],
    ['visit', null],
  ]);
  assert.equal(results[0].stale, undefined);
  assert.equal(results[1].stale, undefined);
});
