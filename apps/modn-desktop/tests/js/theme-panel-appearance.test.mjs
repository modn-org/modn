import assert from 'node:assert/strict';
import test from 'node:test';
import { createThemePanel } from '../../ui/js/theme/panel.js';
import {
  find,
  findByTestId,
  deferred,
  flush,
  installDom,
} from './support/fake-dom.mjs';

function setup({ listThemes, setAppearance } = {}) {
  installDom();
  globalThis.window = { __MODN_APPEARANCE__: 'system' };
  const host = document.createElement('div');
  document.body.append(host);
  const calls = [];
  const api = {
    listThemes: async (game) => {
      if (listThemes) {
        return listThemes(game);
      }
      return { themes: [], diagnostics: [] };
    },
    setAppearance: async (mode) => {
      calls.push(['appearance', mode]);
      if (setAppearance) {
        return setAppearance(mode);
      }
      return { appearance: mode };
    },
  };
  const control = createThemePanel(host, {
    api,
    loadThemeForGame: async () => ({ applied: false }),
    selectAndApply: async () => ({ applied: true }),
    selectNoneAndApply: async () => ({ applied: false }),
    importAndRefresh: async () => ({ registered: { id: 'night-city' } }),
  });
  const trigger = findByTestId(control.element, 'theme-button');
  const panel = document.getElementById('modn-theme-panel');
  return { control, trigger, panel, calls };
}

async function open(control, trigger) {
  trigger.click();
  await flush();
}

test('without an active game the panel still offers the appearance choices', async () => {
  const { control, trigger, panel } = setup();
  await open(control, trigger);
  for (const id of ['appearance-system', 'appearance-light', 'appearance-dark']) {
    assert.ok(findByTestId(panel, id), `${id} must show`);
  }
  assert.equal(findByTestId(panel, 'appearance-system').getAttribute('aria-pressed'), 'true');
  assert.equal(findByTestId(panel, 'appearance-dark').getAttribute('aria-pressed'), 'false');
});

test('the appearance choices form one named group', async () => {
  const { control, trigger, panel } = setup();
  await open(control, trigger);
  const group = find(panel, (node) => node.getAttribute('role') === 'group');
  assert.ok(group, 'the appearance choices need a group');
  assert.equal(group.getAttribute('aria-label'), 'Appearance');
});

test('choosing Dark stores and marks the app appearance', async () => {
  const { control, trigger, panel, calls } = setup();
  control.setGame('fixture');
  await open(control, trigger);
  findByTestId(panel, 'appearance-dark').click();
  await flush();
  assert.ok(calls.some((call) => call.join('|') === 'appearance|dark'));
  assert.equal(findByTestId(panel, 'appearance-dark').getAttribute('aria-pressed'), 'true');
  assert.equal(findByTestId(panel, 'appearance-system').getAttribute('aria-pressed'), 'false');
});

test('choosing the current appearance starts no change', async () => {
  const { control, trigger, panel, calls } = setup();
  await open(control, trigger);
  findByTestId(panel, 'appearance-system').click();
  await flush();
  assert.equal(calls.filter((call) => call[0] === 'appearance').length, 0);
});

test('a failed appearance command keeps the previous choice and shows the error', async () => {
  const { control, trigger, panel } = setup({
    setAppearance: async () => {
      throw { code: 'IO_ERROR' };
    },
  });
  control.setGame('fixture');
  await open(control, trigger);
  findByTestId(panel, 'appearance-dark').click();
  await flush();
  assert.equal(findByTestId(panel, 'appearance-system').getAttribute('aria-pressed'), 'true');
  assert.equal(findByTestId(panel, 'appearance-dark').getAttribute('aria-pressed'), 'false');
  assert.match(panel.textContent, /could not read or write/);
});

test('a pending appearance change ignores a second choice after a game change', async () => {
  const gate = deferred();
  let calls = 0;
  const { control, trigger, panel } = setup({
    setAppearance: async (mode) => {
      calls += 1;
      if (calls === 1) {
        await gate.promise;
      }
      return { appearance: mode };
    },
  });
  control.setGame('fixture');
  await open(control, trigger);
  findByTestId(panel, 'appearance-dark').click();
  control.setGame('other');
  findByTestId(panel, 'appearance-light').click();
  assert.equal(calls, 1);
  gate.resolve();
  await flush();
  assert.equal(findByTestId(panel, 'appearance-dark').getAttribute('aria-pressed'), 'true');
});

test('reopening the panel clears an appearance error', async () => {
  const { control, trigger, panel } = setup({
    setAppearance: async () => {
      throw { code: 'IO_ERROR' };
    },
  });
  control.setGame('fixture');
  await open(control, trigger);
  findByTestId(panel, 'appearance-dark').click();
  await flush();
  assert.match(panel.textContent, /could not read or write/);
  trigger.click();
  await flush();
  trigger.click();
  await flush();
  assert.doesNotMatch(panel.textContent, /could not read or write/);
});

test('the appearance choices stay available when themes are unavailable', async () => {
  const { control, trigger, panel } = setup({
    listThemes: async () => {
      throw { code: 'BACKEND_FAILED' };
    },
  });
  control.setGame('fixture');
  await open(control, trigger);
  assert.match(panel.textContent, /Themes are unavailable/);
  assert.ok(findByTestId(panel, 'appearance-dark'));
});
