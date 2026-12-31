import assert from 'node:assert/strict';
import test from 'node:test';

import { createRecentMenu } from '../../ui/js/library/recent.js';
import {
  findAllByClass,
  flush,
  findByTestId,
  installDom,
  installWindow,
} from './support/fake-dom.mjs';

const ENTRY = {
  id: 'op-install-1',
  kind: 'install',
  installation: 'C:/game',
  packages: [{ mod_id: 'cool-mod' }],
};

function installBackend() {
  installWindow({
    invoke: async (command) => {
      if (command === 'history') {
        return [ENTRY];
      }
      if (command === 'undo') {
        throw {
          code: 'APPROVAL_REQUIRED',
          approval: {
            nativeInjector: true,
            executables: ['C:/game/bin/patch.exe'],
            complete: true,
          },
        };
      }
      return {};
    },
  });
}

test('reopening Recent keeps the pending approval prompt of an entry', async () => {
  const document = installDom();
  installBackend();
  const menu = createRecentMenu({ gameId: 'game', path: 'C:/game', onChanged() {}, undoHost: null });
  document.body.append(menu);
  const recent = findByTestId(menu, 'library-recent');
  recent.click();
  await flush();
  findByTestId(menu, 'recent-undo').click();
  await flush();
  const prompt = findByTestId(document.body, 'prompt');
  assert.ok(findByTestId(prompt, 'ask-allow'), 'the ask renders for the Undo refusal');
  assert.equal(findByTestId(menu, 'ask-allow'), null, 'the ask is not inside the menu');
  assert.match(prompt.textContent, /C:\/game\/bin\/patch\.exe/);
  recent.click();
  assert.equal(menu.querySelector('.modn-recent__menu').hidden, true);
  recent.click();
  await flush();
  assert.equal(
    findAllByClass(prompt, 'modn-approval__actions').length,
    1,
    'the reloaded menu leaves the one pending ask in the prompt layer',
  );
  assert.ok(findByTestId(prompt, 'ask-allow'), 'Allow is still reachable after the reload');
});

test('an entry without a pending ask does not carry one into a reload', async () => {
  const document = installDom();
  installWindow({
    invoke: async (command) => (command === 'history' ? [ENTRY] : {}),
  });
  const menu = createRecentMenu({ gameId: 'game', path: 'C:/game', onChanged() {}, undoHost: null });
  document.body.append(menu);
  const recent = findByTestId(menu, 'library-recent');
  recent.click();
  await flush();
  recent.click();
  recent.click();
  await flush();
  assert.equal(findByTestId(document.body, 'ask-allow'), null);
  assert.ok(findByTestId(menu, 'recent-undo'), 'the row still offers Undo');
});

test('a profile switch is listed without Undo, because Modn cannot undo it', async () => {
  const document = installDom();
  installWindow({
    invoke: async () => [
      { ...ENTRY, id: 'op-switch', kind: 'profile_switch', packages: [] },
      ENTRY,
    ],
  });
  const menu = createRecentMenu({ gameId: 'game', path: 'C:/game', onChanged() {} });
  document.body.append(menu);
  findByTestId(menu, 'library-recent').click();
  await flush();
  const rows = findAllByClass(menu, 'modn-recent__entry');
  assert.deepEqual(
    rows.map((row) => row.textContent),
    ['Switched the profile', 'Installed cool-modUndo'],
  );
});

test('Recent lists only the operations of the open installation', async () => {
  const document = installDom();
  const undone = [];
  installWindow({
    invoke: async (command, args) => {
      if (command === 'history') {
        return [
          { ...ENTRY, id: 'op-other', installation: '\\\\?\\D:\\Other' },
          { ...ENTRY, id: 'op-open', installation: '\\\\?\\C:\\Game' },
        ];
      }
      if (command === 'undo') {
        undone.push(args.operationId);
      }
      return {};
    },
  });
  const menu = createRecentMenu({ gameId: 'game', path: 'C:\\Game', onChanged() {} });
  document.body.append(menu);
  findByTestId(menu, 'library-recent').click();
  await flush();
  assert.equal(findAllByClass(menu, 'modn-recent__entry').length, 1);
  findByTestId(menu, 'recent-undo').click();
  await flush();
  assert.deepEqual(undone, ['op-open']);
});
