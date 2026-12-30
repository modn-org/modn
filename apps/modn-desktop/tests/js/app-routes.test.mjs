import assert from 'node:assert/strict';
import test from 'node:test';

import { findByTestId, fire, flush, installDom, installWindow } from './support/fake-dom.mjs';

const BROWSE = '#/game/demo/browse?path=C%3A%2Fgame';

async function openApp(answers = {}) {
  const document = installDom();
  for (const id of ['modn-view', 'modn-theme-host']) {
    const host = document.createElement('div');
    host.id = id;
    document.body.append(host);
  }
  const replies = {
    list_games: [],
    detect_games: { installations: [] },
    nxm_handler_status: { handler: 'unset' },
    take_nxm_links: [],
    list_installations: [
      { game_id: 'demo', path: 'C:/game' },
      { game_id: 'demo', path: 'D:/game' },
    ],
    catalog: [{ id: 'alpha', bucket: 'main', name: 'Alpha', version: '1.0' }],
    list_packages: [],
    list_collections: [{ bucket: 'main', id: 'starter', name: 'Starter', mods: ['alpha'] }],
    ...answers,
  };
  const { window } = installWindow({ invoke: async (command) => replies[command] ?? {} });
  let route = () => {};
  let hash = '';
  window.addEventListener = (type, listener) => {
    route = type === 'hashchange' ? listener : route;
  };
  window.location = {
    get hash() {
      return hash;
    },
    set hash(next) {
      hash = next;
      route();
    },
  };
  const app = await import('../../ui/js/app.js');
  await flush();
  return { app, root: document.getElementById('modn-view') };
}

test('the router keeps one view for the pages of a game and leads back to the last page', async () => {
  const { app, root } = await openApp();
  window.location.hash = BROWSE;
  await flush();
  const signal = app.currentViewSignal();
  assert.equal(findByTestId(root, 'page-title').textContent, 'Browse');

  window.location.hash = '#/game/demo/installed?path=C%3A%2Fgame';
  assert.equal(app.currentViewSignal(), signal, 'a page change mounts no new view');
  assert.equal(findByTestId(root, 'page-title').textContent, 'Installed');
  assert.equal(document.activeElement, findByTestId(root, 'page-title'));

  const picker = findByTestId(root, 'library-installation');
  picker.value = 'D:/game';
  fire(picker, 'change');
  await flush();
  assert.equal(window.location.hash, '#/game/demo/installed?path=D%3A%2Fgame');
  assert.notEqual(app.currentViewSignal(), signal, 'another installation is another view');

  window.location.hash = '#/game/demo/mod/alpha?path=D%3A%2Fgame';
  await flush();
  assert.equal(
    findByTestId(root, 'details-back').href,
    '#/game/demo/installed?path=D%3A%2Fgame',
  );
});

test('a collection has its own screen, and its page stops when the user leaves', async () => {
  const root = document.getElementById('modn-view');
  const app = await import('../../ui/js/app.js');
  window.location.hash = '#/game/demo/collections/main/starter?path=C%3A%2Fgame';
  await flush();
  assert.equal(findByTestId(root, 'collection-facts').textContent, '1 mod from the bucket main');
  const signal = app.currentViewSignal();
  window.location.hash = BROWSE;
  await flush();
  assert.equal(signal.aborted, true);
});

test('a page change while the game loads keeps the focus on its heading', async () => {
  const root = document.getElementById('modn-view');
  window.location.hash = BROWSE;
  await Promise.resolve();
  await Promise.resolve();
  await Promise.resolve();
  window.location.hash = '#/game/demo/collections?path=C%3A%2Fgame';
  await flush();
  assert.equal(findByTestId(root, 'page-title').textContent, 'Collections');
  assert.equal(document.activeElement, findByTestId(root, 'page-title'));
});
