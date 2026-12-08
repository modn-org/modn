import assert from 'node:assert/strict';
import test from 'node:test';

import { render } from '../../ui/js/home.js';
import {
  deferred,
  find,
  findByTestId,
  flush,
  installDom,
  installWindow,
} from './support/fake-dom.mjs';

test('Home shows the incompatible state database card and recovers on Scan', async () => {
  const document = installDom();
  const root = document.createElement('div');
  document.body.append(root);

  let mismatch = true;
  const calls = [];
  installWindow({
    invoke: async (command, args) => {
      calls.push({ command, args });
      if (command === 'nxm_handler_status') {
        return { handler: 'unset' };
      }
      if (mismatch && (command === 'list_games' || command === 'detect_games')) {
        throw { code: 'STATE_SCHEMA_MISMATCH', message: 'secret-raw-path' };
      }
      if (command === 'list_games') {
        return [];
      }
      if (command === 'detect_games') {
        return { installations: [] };
      }
      return {};
    },
  });

  await render(root);
  await flush();

  const status = find(root, (node) => node.getAttribute('role') === 'status');
  assert.ok(status, 'Home renders a status line');
  assert.match(status.textContent, /state\.sqlite/);
  assert.doesNotMatch(status.textContent, /secret-raw-path/);

  assert.ok(
    findByTestId(root, 'home-state-mismatch'),
    'Home renders the incompatible state database card',
  );
  assert.equal(findByTestId(root, 'home-empty'), null);

  const openButton = findByTestId(root, 'home-open-log-folder');
  assert.ok(openButton, 'Home offers Open state folder on schema mismatch');
  openButton.click();
  await flush();
  assert.equal(
    calls.filter((call) => call.command === 'open_log_folder').length,
    1,
    'clicking Open state folder invokes open_log_folder',
  );

  mismatch = false;
  findByTestId(root, 'home-scan').click();
  await flush();

  assert.equal(findByTestId(root, 'home-state-mismatch'), null);
  assert.ok(
    findByTestId(root, 'home-empty'),
    'Home shows empty state cleanly once state mismatch is resolved',
  );
});

test('a card blocks navigation while Home removes it', async () => {
  const document = installDom();
  const root = document.createElement('div');
  document.body.append(root);
  const removal = deferred();
  const { window } = installWindow({
    invoke: async (command) => {
      if (command === 'list_games') {
        return [{ game_id: 'demo', path: 'C:/demo', source: 'manual' }];
      }
      if (command === 'detect_games') {
        return { installations: [] };
      }
      if (command === 'list_packages') {
        return [];
      }
      if (command === 'nxm_handler_status') {
        return { handler: 'unset' };
      }
      if (command === 'remove_game') {
        return removal.promise;
      }
      return {};
    },
  });
  window.location = { hash: '' };

  await render(root);
  await flush();

  const card = findByTestId(root, 'game-card-demo');
  assert.ok(card, 'Home shows the registered card');
  const remove = findByTestId(root, 'game-card-remove');
  assert.ok(remove, 'a removable card offers Remove from Modn');
  for (const listener of remove.listeners.get('click') || []) {
    listener({ stopPropagation() {} });
  }
  await flush();

  assert.equal(card.dataset.busy, 'true', 'the whole card is busy while the removal runs');
  assert.equal(card.getAttribute('aria-disabled'), 'true');
  for (const listener of card.listeners.get('keydown') || []) {
    listener({ key: 'Enter', target: card, preventDefault() {} });
  }
  assert.equal(window.location.hash, '', 'a busy card cannot open its game');

  removal.resolve(true);
  await flush();
  assert.equal(window.location.hash, '', 'the removal itself never navigates');
});
