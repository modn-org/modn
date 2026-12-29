import assert from 'node:assert/strict';
import test from 'node:test';

import { createCollectionsCard } from '../../ui/js/library/collections.js';
import { findByTestId, flush, installDom, installWindow } from './support/fake-dom.mjs';

const CTX = { gameId: 'balatro', path: 'C:/game' };

function card(collections) {
  installDom();
  const calls = [];
  installWindow({
    invoke: async (command, args) => {
      calls.push({ command, args });
      return command === 'list_collections' ? collections : {};
    },
  });
  let settled = 0;
  const view = createCollectionsCard(CTX, {
    hooks: {},
    launchUndo: null,
    onSettled: async () => {
      settled += 1;
    },
  });
  document.body.append(view.element);
  return { view, calls, settled: () => settled };
}

test('the card lists every bucket and installs a community collection in one click', async () => {
  const { view, calls, settled } = card([
    { bucket: 'main', id: 'essentials', name: 'Essentials', mods: ['a', 'b'], suggested: true },
    { bucket: 'friends', id: 'extras', name: 'Extras', summary: 'Fun.', mods: ['c'], suggested: false },
  ]);
  await view.load();
  assert.ok(findByTestId(view.element, 'collection-main-essentials'));
  const install = findByTestId(view.element, 'collection-install-friends-extras');
  assert.ok(install, 'a community collection has an Install button');
  install.click();
  await flush();
  await flush();
  const runs = calls.filter((call) => call.command === 'install_collection');
  assert.equal(runs.length, 1);
  assert.equal(runs[0].args.bucket, 'friends');
  assert.equal(runs[0].args.collection, 'extras');
  assert.deepEqual(runs[0].args.skip, []);
  assert.equal(runs[0].args.gameId, 'balatro');
  assert.equal(settled(), 1);
});

test('the card tells a game without collections from a list that failed', async () => {
  const empty = card([]);
  assert.match(empty.view.element.textContent, /Loading/);
  await empty.view.load();
  assert.match(empty.view.element.textContent, /no collection for this game/);

  installDom();
  installWindow({
    invoke: async () => {
      throw { code: 'BACKEND_FAILED', message: 'no' };
    },
  });
  const failing = createCollectionsCard(CTX, { hooks: {}, launchUndo: null, onSettled: () => {} });
  await failing.load();
  assert.match(failing.element.textContent, /did not load/);
  assert.doesNotMatch(failing.element.textContent, /no collection/);
});
