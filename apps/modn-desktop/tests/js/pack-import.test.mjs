import assert from 'node:assert/strict';
import test from 'node:test';

import { createPackImport } from '../../ui/js/library/pack-import.js';
import { flush, installDom, installWindow } from './support/fake-dom.mjs';

const CTX = { gameId: 'demo', path: 'C:/game' };

function control(invoke) {
  installDom();
  const calls = [];
  installWindow({
    invoke: async (command, args) => {
      calls.push({ command, args });
      return invoke(command, args);
    },
  });
  let settled = 0;
  const status = document.createElement('p');
  const button = createPackImport({
    ctx: CTX,
    askHost: document.createElement('div'),
    undoHost: document.createElement('div'),
    status,
    onSettled: () => {
      settled += 1;
    },
    onBlocked: () => {},
  });
  return { button, calls, settled: () => settled };
}

test('Import pack imports the chosen pack lockfile in one run', async () => {
  const { button, calls, settled } = control(async (command) =>
    command === 'pick_pack' ? 'C:/packs/setup.json' : {},
  );
  assert.equal(button.button.textContent, 'Import pack');
  button.button.click();
  await flush();
  await flush();
  const imports = calls.filter((call) => call.command === 'import_pack');
  assert.equal(imports.length, 1);
  const { runId, ...args } = imports[0].args;
  assert.ok(runId, 'the import has a run ID');
  assert.deepEqual(args, {
    gameId: 'demo',
    path: 'C:/game',
    pack: 'C:/packs/setup.json',
    allowNativeInjector: false,
    allowExecutables: [],
  });
  assert.equal(settled(), 1);
});

test('a cancelled pack choice imports nothing', async () => {
  const { button, calls } = control(async () => null);
  button.button.click();
  await flush();
  await flush();
  assert.deepEqual(
    calls.map((call) => call.command),
    ['pick_pack'],
  );
});
