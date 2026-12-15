import assert from 'node:assert/strict';
import test from 'node:test';

import { failureCode, routeFor, startNxmRouting } from '../../ui/js/nxm.js';
import { createNxmSetting } from '../../ui/js/home/nxm-setting.js';
import { messageFor } from '../../ui/js/messages.js';
import { findByTestId, flush, installDom, installWindow } from './support/fake-dom.mjs';

const RESOLUTION = {
  handle: 'nxm-1',
  game_domain: 'cyberpunk2077',
  mod_id: 6945,
  file_id: 222,
  matches: [
    { selector: 'main/cyberpunk-2077/old', game: 'cyberpunk-2077', mod: 'old', current: false },
    { selector: 'main/cyberpunk-2077/example', game: 'cyberpunk-2077', mod: 'example', current: true },
  ],
};

test('a current release opens its details with the link handle', () => {
  const route = routeFor(RESOLUTION, [{ game_id: 'cyberpunk-2077', path: 'C:/Games/CP 2077' }]);
  assert.equal(
    route.href,
    '#/game/cyberpunk-2077/mod/example?path=C%3A%2FGames%2FCP+2077&nxm=nxm-1',
  );
});

const DIRECT = {
  handle: 'nxm-7',
  game_domain: 'cyberpunk2077',
  mod_id: 6945,
  file_id: 222,
  game: 'cyberpunk-2077',
  matches: [],
};

test('an uncataloged link opens its game library with the link handle', () => {
  const route = routeFor(DIRECT, [{ game_id: 'cyberpunk-2077', path: 'C:/Games/CP 2077' }]);
  assert.equal(
    route.href,
    '#/game/cyberpunk-2077?path=C%3A%2FGames%2FCP+2077&nxm=nxm-7',
  );
});

test('an uncataloged link without a known game or installation is refused', () => {
  assert.deepEqual(routeFor({ ...DIRECT, game: null }, [{ path: 'C:/g' }]), {
    code: 'NXM_NO_GAME',
  });
  assert.deepEqual(routeFor(DIRECT, []), { code: 'NXM_NO_INSTALLATION' });
  assert.notEqual(messageFor('NXM_NO_GAME'), messageFor('UNKNOWN_CODE'));
});

test('an older release or a missing installation is refused with a message', () => {
  const older = { ...RESOLUTION, matches: [RESOLUTION.matches[0]] };
  assert.deepEqual(routeFor(older, [{ path: 'C:/g' }]), { code: 'NXM_OLDER_RELEASE' });
  assert.deepEqual(routeFor(RESOLUTION, []), { code: 'NXM_NO_INSTALLATION' });
  assert.equal(failureCode({ code: 'INVALID_ARGUMENTS' }), 'NXM_INVALID');
  assert.equal(failureCode({ code: 'MOD_NOT_FOUND' }), 'NXM_UNMATCHED');
  for (const code of ['NXM_INVALID', 'NXM_UNMATCHED', 'NXM_OLDER_RELEASE', 'NXM_NO_INSTALLATION']) {
    assert.notEqual(messageFor(code), messageFor('UNKNOWN_CODE'), code);
  }
});

function fakeApi(handles, resolve) {
  const calls = { dismissed: [], listener: null };
  const api = {
    takeNxmLinks: async () => handles.splice(0),
    resolveNxm: resolve,
    listInstallations: async () => [{ path: 'C:/g' }],
    dismissNxm: async ({ handle }) => calls.dismissed.push(handle),
    onNxmLink: async (callback) => {
      calls.listener = callback;
    },
  };
  return { api, calls };
}

test('held links open at start and when a new link arrives', async () => {
  const handles = ['nxm-1'];
  const { api, calls } = fakeApi(handles, async ({ handle }) => ({ ...RESOLUTION, handle }));
  const visited = [];
  await startNxmRouting({ api, navigate: (href) => visited.push(href), toast: () => {} });
  assert.equal(visited.length, 1);
  assert.ok(calls.listener, 'the listener is registered before the first drain');
  handles.push('nxm-2');
  calls.listener();
  await new Promise((resolve) => setTimeout(resolve, 0));
  assert.equal(visited.length, 2);
  assert.match(visited[1], /nxm=nxm-2$/);
  assert.deepEqual(calls.dismissed, [], 'an opened link stays held for its install');
});

test('an uncataloged link navigates to the library and stays held for its review', async () => {
  const seen = [];
  const { api, calls } = fakeApi(['nxm-7'], async ({ handle }) => ({ ...DIRECT, handle }));
  api.listInstallations = async ({ gameId }) => {
    seen.push(gameId);
    return [{ path: 'C:/g' }];
  };
  const visited = [];
  await startNxmRouting({ api, navigate: (href) => visited.push(href), toast: () => {} });
  assert.deepEqual(seen, ['cyberpunk-2077']);
  assert.deepEqual(visited, ['#/game/cyberpunk-2077?path=C%3A%2Fg&nxm=nxm-7']);
  assert.deepEqual(calls.dismissed, [], 'the direct review still needs the handle');
});

test('an uncataloged link for an unknown game is dismissed with a message', async () => {
  const { api, calls } = fakeApi(['nxm-8'], async ({ handle }) => ({
    ...DIRECT,
    handle,
    game: null,
  }));
  const toasts = [];
  await startNxmRouting({
    api,
    navigate: () => assert.fail('no navigation'),
    toast: (m) => toasts.push(m),
  });
  assert.deepEqual(toasts, [messageFor('NXM_NO_GAME')]);
  assert.deepEqual(calls.dismissed, ['nxm-8']);
});

test('a link that fails to resolve is dismissed with a message', async () => {
  const { api, calls } = fakeApi(['nxm-3'], async () => {
    throw { code: 'INVALID_ARGUMENTS' };
  });
  const toasts = [];
  await startNxmRouting({ api, navigate: () => assert.fail('no navigation'), toast: (m) => toasts.push(m) });
  assert.deepEqual(toasts, [messageFor('NXM_INVALID')]);
  assert.deepEqual(calls.dismissed, ['nxm-3']);
});

test('a failed drain still opens the next link', async () => {
  const handles = [];
  const { api, calls } = fakeApi(handles, async ({ handle }) => ({ ...RESOLUTION, handle }));
  const take = api.takeNxmLinks;
  let failures = 1;
  api.takeNxmLinks = async () => {
    if (failures > 0) {
      failures -= 1;
      throw new Error('ipc');
    }
    return take();
  };
  const visited = [];
  const toasts = [];
  await startNxmRouting({
    api,
    navigate: (href) => visited.push(href),
    toast: (message) => toasts.push(message),
  });
  assert.deepEqual(visited, []);
  assert.deepEqual(toasts, [messageFor('NXM_EXPIRED')]);
  handles.push('nxm-4');
  calls.listener();
  await new Promise((resolve) => setTimeout(resolve, 0));
  assert.equal(visited.length, 1);
  assert.match(visited[0], /nxm=nxm-4$/);
  assert.deepEqual(toasts, [messageFor('NXM_EXPIRED')]);
});

test('a failed dismissal still opens the next link', async () => {
  const handles = ['nxm-5'];
  const { api, calls } = fakeApi(handles, async ({ handle }) => {
    if (handle === 'nxm-5') {
      throw { code: 'INVALID_ARGUMENTS' };
    }
    return { ...RESOLUTION, handle };
  });
  const dismiss = api.dismissNxm;
  api.dismissNxm = async ({ handle }) => {
    if (handle === 'nxm-5') {
      throw new Error('ipc');
    }
    return dismiss({ handle });
  };
  const visited = [];
  const toasts = [];
  await startNxmRouting({
    api,
    navigate: (href) => visited.push(href),
    toast: (message) => toasts.push(message),
  });
  assert.deepEqual(toasts, [messageFor('NXM_INVALID'), messageFor('NXM_EXPIRED')]);
  handles.push('nxm-6');
  calls.listener();
  await new Promise((resolve) => setTimeout(resolve, 0));
  assert.equal(visited.length, 1);
  assert.match(visited[0], /nxm=nxm-6$/);
  assert.deepEqual(toasts, [messageFor('NXM_INVALID'), messageFor('NXM_EXPIRED')]);
});

test('a failed handler read keeps the toggle disabled and offers Retry', async () => {
  installDom();
  installWindow();
  let fail = true;
  const calls = [];
  const card = createNxmSetting({
    status: async () => {
      if (fail) {
        throw { code: 'INVALID_ARGUMENTS' };
      }
      return { handler: 'unset' };
    },
    set: async ({ register }) => {
      calls.push(register);
      return { handler: register ? 'modn' : 'unset', message: '' };
    },
  });
  await card.ready;

  const box = findByTestId(card, 'nxm-handler');
  assert.equal(box.disabled, true, 'an unknown handler leaves the checkbox disabled');
  assert.equal(box.checked, false, 'an unknown handler never shows Modn as the owner');
  const retry = findByTestId(card, 'nxm-handler-retry');
  assert.equal(retry.hidden, false, 'a failed read offers Retry');
  const note = findByTestId(card, 'nxm-handler-note');
  assert.match(note.textContent, /Retry/);

  fail = false;
  retry.click();
  await flush();
  assert.equal(box.disabled, false, 'a known handler enables the checkbox');
  assert.equal(retry.hidden, true, 'a retry that works retires its button');
  assert.equal(note.textContent, '');
  assert.deepEqual(calls, [], 'reading the handler never writes it');
});

test('a handler change shows the stored owner and keeps the checkbox usable', async () => {
  installDom();
  installWindow();
  const card = createNxmSetting({
    status: async () => ({ handler: 'unset' }),
    set: async ({ register }) => ({ handler: register ? 'modn' : 'unset', message: 'Saved.' }),
  });
  await card.ready;

  const box = findByTestId(card, 'nxm-handler');
  box.checked = true;
  for (const listener of box.listeners.get('change') || []) {
    await listener();
  }
  assert.equal(box.disabled, false);
  assert.equal(box.checked, true);
  assert.equal(findByTestId(card, 'nxm-handler-note').textContent, 'Saved.');
});
