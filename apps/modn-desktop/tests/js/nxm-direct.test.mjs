import assert from 'node:assert/strict';
import test from 'node:test';

import { openDirectReview } from '../../ui/js/details/plan.js';
import { openNxmDirect } from '../../ui/js/library/nxm-direct.js';
import { messageFor } from '../../ui/js/messages.js';
import { findAllByClass, findByTestId, flush, installDom, installWindow } from './support/fake-dom.mjs';

const PLAN = {
  archive_blake3: 'a'.repeat(64),
  status: 'reviewable',
  metadata_only: true,
  operations: [
    { source: 'mod.zip', destination: 'mods/one.lua', kind: 'write' },
    { source: 'old.dll', destination: 'bin/old.dll', kind: 'remove' },
  ],
  blockers: [],
  review_identity: 'b'.repeat(64),
};

const SCHEMA = {
  steps: [
    {
      name: 'Main',
      visible: null,
      groups: [
        {
          name: 'Size',
          rule: 'exactly_one',
          options: [
            { name: 'Small', default_type: 'optional', type_patterns: [], flags: [] },
            { name: 'Large', default_type: 'recommended', type_patterns: [], flags: [] },
          ],
        },
      ],
    },
  ],
  defaults: [{ step: 'Main', group: 'Size', plugins: ['Large'] }],
  defaults_error: null,
};

function fire(node, type) {
  for (const listener of [...(node.listeners.get(type) || [])]) {
    listener.call(node, { type, target: node });
  }
}

function assertOnlyReviewHooks(root) {
  const visit = (node) => {
    const names = node.className.split(/\s+/).filter(Boolean);
    assert.ok(
      names.length > 0,
      `${node.tagName.toLowerCase()} inside the review carries no hook class`,
    );
    for (const name of names) {
      assert.ok(
        name.startsWith('modn-review'),
        `${node.tagName.toLowerCase()} carries ${name}; the review allows only modn-review* hooks`,
      );
    }
    for (const child of node.children) {
      visit(child);
    }
  };
  visit(root);
}

function promptOf(document) {
  return findByTestId(document.body, 'prompt');
}

test('the direct review opens in the prompt layer with only review hooks', async () => {
  const document = installDom();
  installWindow();
  const app = document.createElement('div');
  app.className = 'modn-app';
  document.body.append(app);
  openDirectReview({
    plan: PLAN,
    onInstall: async () => {},
    onDismiss: () => {},
    onDone: async () => {},
  });
  const prompt = promptOf(document);
  const section = prompt.lastElementChild;
  assert.equal(prompt.parentNode, document.body);
  assert.equal(section.getAttribute('data-modn-protected'), 'install-review');
  assert.equal(app.contains(section), false);
  assert.equal(findAllByClass(section, 'modn-review__row').length, 2);
  assert.match(findByTestId(section, 'nxm-direct-status').textContent, /2 files/);
  assertOnlyReviewHooks(section);
  findByTestId(section, 'nxm-direct-close').click();
});

test('installing the review closes it without dismissing the handle', async () => {
  const document = installDom();
  installWindow();
  let installs = 0;
  let done = 0;
  let dismissed = 0;
  openDirectReview({
    plan: PLAN,
    onInstall: async (approvals) => {
      installs += 1;
      assert.deepEqual(approvals, { native: false, executables: [] });
    },
    onDismiss: () => {
      dismissed += 1;
    },
    onDone: async () => {
      done += 1;
    },
  });
  findByTestId(promptOf(document), 'nxm-direct-install').click();
  await flush();
  await flush();
  assert.equal(installs, 1);
  assert.equal(done, 1);
  assert.equal(dismissed, 0, 'Rust forgets the handle on commit, not the dismissal');
  assert.equal(promptOf(document).open, false);
});

test('cancelling the review dismisses the handle', () => {
  const document = installDom();
  installWindow();
  let dismissed = 0;
  openDirectReview({
    plan: PLAN,
    onInstall: async () => assert.fail('cancel must not install'),
    onDismiss: () => {
      dismissed += 1;
    },
    onDone: async () => {},
  });
  findByTestId(promptOf(document), 'nxm-direct-close').click();
  assert.equal(dismissed, 1);
  assert.equal(promptOf(document).open, false);
});

test('escaping the review dismisses the handle', () => {
  const document = installDom();
  installWindow();
  let dismissed = 0;
  openDirectReview({
    plan: PLAN,
    onInstall: async () => {},
    onDismiss: () => {
      dismissed += 1;
    },
    onDone: async () => {},
  });
  const prompt = promptOf(document);
  prompt.open = false;
  fire(prompt, 'close');
  assert.equal(dismissed, 1, 'Escape closes the dialog and dismisses');
});

test('an approval refusal asks in the protected layer and resends with the grant', async () => {
  const document = installDom();
  installWindow();
  const attempts = [];
  let done = 0;
  let dismissed = 0;
  openDirectReview({
    plan: {
      ...PLAN,
      blockers: [{ code: 'EXECUTABLE_PAYLOAD', message: 'Executable payload', executable: 'bin/patch.exe' }],
    },
    onInstall: async (approvals) => {
      attempts.push(approvals);
      if (attempts.length === 1) {
        throw {
          code: 'APPROVAL_REQUIRED',
          approval: { nativeInjector: false, executables: ['bin/patch.exe'], complete: true },
        };
      }
    },
    onDismiss: () => {
      dismissed += 1;
    },
    onDone: async () => {
      done += 1;
    },
  });
  const prompt = promptOf(document);
  assert.match(findByTestId(prompt, 'nxm-direct-approval').textContent, /Approval needed: 1 executable/);
  findByTestId(prompt, 'nxm-direct-install').click();
  await flush();
  await flush();
  const ask = findByTestId(prompt, 'ask-allow');
  assert.ok(ask, 'the approval ask replaces the review');
  assert.equal(dismissed, 0, 'opening the ask must not forget the handle');
  ask.click();
  await flush();
  await flush();
  assert.equal(attempts.length, 2);
  assert.deepEqual(attempts[1], { native: false, executables: ['bin/patch.exe'] });
  assert.equal(done, 1);
  assert.equal(dismissed, 0);
});

test('a failed plan dismisses the handle and reports the mapped message', async () => {
  installDom();
  const calls = [];
  installWindow({
    raw: true,
    invoke: async (command, args) => {
      calls.push({ command, op: args.request.op, handle: args.request.handle });
      if (args.request.op === 'plan_direct') {
        throw { code: 'MOD_NOT_FOUND' };
      }
      return null;
    },
  });
  const errors = [];
  await openNxmDirect('nxm-3', {
    ctx: { gameId: 'demo', path: 'C:/game' },
    host: document.createElement('div'),
    hooks: {},
    launchUndo: null,
    onSettled: async () => {},
    onError: (message) => errors.push(message),
  });
  assert.deepEqual(errors, [messageFor('NXM_UNMATCHED')]);
  assert.deepEqual(
    calls.map((call) => call.op),
    ['plan_direct', 'dismiss'],
  );
  assert.equal(calls[1].handle, 'nxm-3');
});

test('a FOMOD schema opens the wizard and its install carries the handle', async () => {
  const document = installDom();
  installWindow({
    raw: true,
    invoke: async (command, args) => {
      if (args.request.op === 'plan_direct') {
        return { ...PLAN, handle: 'nxm-4', mod_id: 6945, file_id: 222, fomod: SCHEMA };
      }
      if (args.request.op === 'install_nxm_direct') {
        return { operationId: 'op-1' };
      }
      return null;
    },
  });
  const host = document.createElement('div');
  document.body.append(host);
  let settled = 0;
  await openNxmDirect('nxm-4', {
    ctx: { gameId: 'demo', path: 'C:/game' },
    host,
    hooks: {},
    launchUndo: null,
    onSettled: async () => {
      settled += 1;
    },
    onError: (message) => assert.fail(message),
  });
  const wizard = findByTestId(host, 'fomod-wizard');
  assert.ok(wizard, 'the wizard replaces the plain review for a FOMOD archive');
  assert.match(wizard.textContent, /6945/);
  assert.equal(findByTestId(document.body, 'prompt'), null, 'no review modal opens');
  const install = findByTestId(wizard, 'fomod-install');
  install.click();
  await flush();
  await flush();
  assert.equal(settled, 1);
  assert.equal(findByTestId(host, 'fomod-wizard'), null, 'the wizard host clears after install');
});
