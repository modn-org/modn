import assert from 'node:assert/strict';
import test from 'node:test';

import { createPinButton } from '../../ui/js/library/pin.js';
import { createTile } from '../../ui/js/library/tile.js';
import { findAllByClass, findByTestId, flush, installDom, installWindow } from './support/fake-dom.mjs';

const CTX = { gameId: 'demo', path: 'C:/game' };

function model(pkg) {
  return {
    key: `package-${pkg.id}`,
    modId: 'demo',
    name: 'Demo Mod',
    version: '1.0.0',
    bucket: 'main',
    nativeInjector: false,
    hasUpdate: false,
    installedPackage: pkg,
  };
}

test('Pin pins the package through set_pin and refreshes', async () => {
  installDom();
  const calls = [];
  installWindow({
    invoke: async (command, args) => {
      calls.push({ command, args });
      return { package: 'pkg-1', pinned: true, changed: true };
    },
  });
  let changed = 0;
  const button = createPinButton({ id: 'pkg-1', pinned: false }, 'Demo Mod', CTX, () => {
    changed += 1;
  });
  assert.equal(button.textContent, 'Pin');
  button.click();
  await flush();
  assert.deepEqual(calls, [
    {
      command: 'set_pin',
      args: { gameId: 'demo', path: 'C:/game', packageId: 'pkg-1', pinned: true },
    },
  ]);
  assert.equal(changed, 1);
});

test('a pinned package shows Pinned and offers Unpin', () => {
  installDom();
  installWindow();
  const tile = createTile(model({ id: 'pkg-1', pinned: true, catalog: null }), CTX, {
    onChanged: () => {},
    operations: new Map(),
  });
  const tags = findAllByClass(tile, 'modn-tag').map((tag) => tag.textContent);
  assert.ok(tags.includes('Pinned'), `tags: ${tags}`);
  assert.equal(findByTestId(tile, 'tile-unpin').textContent, 'Unpin');
});

test('a pin blocked by a pending transaction asks the Library to offer Recover', async () => {
  installDom();
  installWindow({
    invoke: async () => {
      throw { code: 'PENDING_TRANSACTION', message: 'unfinished transaction' };
    },
  });
  let pending = 0;
  let changed = 0;
  const button = createPinButton(
    { id: 'pkg-1', pinned: false },
    'Demo Mod',
    CTX,
    () => {
      changed += 1;
    },
    () => {
      pending += 1;
    },
  );
  button.click();
  await flush();
  assert.equal(pending, 1);
  assert.equal(changed, 0);
});

test('a write blocked by a pending transaction asks the Library to offer Recover', async () => {
  installDom();
  installWindow({
    invoke: async (command) => {
      if (command === 'uninstall') {
        throw { code: 'PENDING_TRANSACTION', message: 'unfinished transaction' };
      }
      return {};
    },
  });
  let pending = 0;
  const tile = createTile(model({ id: 'pkg-1', pinned: false, catalog: null }), CTX, {
    onChanged: () => {},
    operations: new Map(),
    onPending: () => {
      pending += 1;
    },
  });
  findAllByClass(tile, 'modn-op__button')[0].click();
  await flush();
  assert.equal(pending, 1);
});
