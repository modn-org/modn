import assert from 'node:assert/strict';
import test from 'node:test';

import { canAdopt, createAdoptButton } from '../../ui/js/details/adopt.js';
import { createNxmSetting } from '../../ui/js/home/nxm-setting.js';
import { findByTestId, flush, installDom, installWindow } from './support/fake-dom.mjs';

function change(input, checked) {
  input.checked = checked;
  for (const listener of input.listeners.get('change') || []) {
    listener.call(input, { type: 'change', target: input });
  }
}

test('Adopt existing files shows only for a catalog mod that Modn does not manage', () => {
  assert.equal(canAdopt({ entry: { id: 'a' }, installed: null }), true);
  assert.equal(canAdopt({ entry: { id: 'a' }, installed: { id: 'a' } }), false);
  assert.equal(canAdopt({ entry: null, installed: null }), false);
});

test('one click adopts the mod from its catalog release', async () => {
  installDom();
  const calls = [];
  installWindow({
    invoke: async (command, args) => {
      calls.push({ command, args });
      return { package: 'manual-pack' };
    },
  });
  let settled = 0;
  const adopt = createAdoptButton(
    { gameId: 'demo', path: 'C:/game', modId: 'manual-pack' },
    {
      onSettled: () => {
        settled += 1;
      },
      onError: (message) => assert.fail(message),
    },
  );
  document.body.append(adopt.element);
  assert.equal(adopt.button.textContent, 'Adopt existing files');
  adopt.button.click();
  await flush();
  await flush();
  const runs = calls.filter((call) => call.command === 'adopt_catalog');
  assert.equal(runs.length, 1);
  assert.equal(runs[0].args.modId, 'manual-pack');
  assert.equal(runs[0].args.path, 'C:/game');
  assert.equal(settled, 1);
});

test('the nxm setting shows the handler and registers Modn on a check', async () => {
  installDom();
  const requests = [];
  const card = createNxmSetting({
    status: async () => ({ handler: 'other_program' }),
    set: async ({ register }) => {
      requests.push(register);
      return { handler: register ? 'modn' : 'unset', message: 'changed' };
    },
  });
  await card.ready;
  const box = findByTestId(card, 'nxm-handler');
  assert.equal(box.checked, false);
  assert.equal(box.disabled, false);
  assert.match(findByTestId(card, 'nxm-handler-note').textContent, /Another program/);
  change(box, true);
  await flush();
  assert.deepEqual(requests, [true]);
  assert.equal(box.checked, true);
  assert.equal(findByTestId(card, 'nxm-handler-note').textContent, 'changed');
});

test('a failed handler change restores the checkbox', async () => {
  installDom();
  const card = createNxmSetting({
    status: async () => ({ handler: 'modn' }),
    set: async () => {
      throw { code: 'BACKEND_FAILED', message: 'no' };
    },
  });
  await card.ready;
  const box = findByTestId(card, 'nxm-handler');
  assert.equal(box.checked, true);
  change(box, false);
  await flush();
  assert.equal(box.checked, true);
});
