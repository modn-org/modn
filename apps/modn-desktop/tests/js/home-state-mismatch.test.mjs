import assert from 'node:assert/strict';
import test from 'node:test';

import { render } from '../../ui/js/home.js';
import { find, findByTestId, flush, installDom, installWindow } from './support/fake-dom.mjs';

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
