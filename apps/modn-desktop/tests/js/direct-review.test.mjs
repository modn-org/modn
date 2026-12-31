import assert from 'node:assert/strict';
import test from 'node:test';

import { openDirectReview } from '../../ui/js/details/plan.js';
import { openNxmDirect } from '../../ui/js/library/nxm-direct.js';
import { messageFor } from '../../ui/js/messages.js';
import {
  deferred,
  findByTestId,
  flush,
  installDom,
  installWindow,
  lastToast,
} from './support/fake-dom.mjs';

const PLAN = {
  operations: [{ source: 'mod.zip', destination: 'mods/one.lua', kind: 'write' }],
  blockers: [{ code: 'EXECUTABLE_PAYLOAD', message: 'Executable', executable: 'bin/patch.exe' }],
};

function openReview(overrides = {}) {
  const document = installDom();
  let emit = null;
  const listening = overrides.listening ?? null;
  installWindow({
    listen: async (_event, callback) => {
      emit = callback;
      if (listening) {
        await listening.promise;
      }
      return () => {};
    },
  });
  const review = openDirectReview({
    plan: PLAN,
    onInstall: async () => ({ operationId: 'op-1' }),
    onDismiss: () => {},
    onDone: async () => {},
    ...overrides,
  });
  const prompt = findByTestId(document.body, 'prompt');
  return {
    review,
    prompt,
    install: findByTestId(prompt, 'nxm-direct-install'),
    cancel: findByTestId(prompt, 'nxm-direct-close'),
    status: findByTestId(prompt, 'nxm-direct-status'),
    emit: (runId, event) => emit({ payload: { runId, event } }),
  };
}

test('a refusal that names no capability asks for the executables of the shown plan', async () => {
  const attempts = [];
  const { prompt, install } = openReview({
    onInstall: async (approvals) => {
      attempts.push(approvals);
      if (attempts.length === 1) {
        throw { code: 'APPROVAL_REQUIRED' };
      }
      return { operationId: 'op-1' };
    },
  });
  install.click();
  await flush();
  await flush();
  const allow = findByTestId(prompt, 'ask-allow');
  assert.ok(allow, 'the plan fills in what the refusal leaves out');
  assert.match(prompt.textContent, /bin\/patch\.exe/);
  allow.click();
  await flush();
  await flush();
  assert.deepEqual(attempts[1], { native: false, executables: ['bin/patch.exe'] });
});

test('a commit in progress shows Finishing and takes no cancel', async () => {
  const writing = deferred();
  let runId = null;
  const { prompt, install, cancel, status, emit } = openReview({
    onInstall: async (_approvals, run) => {
      runId = run.runId;
      return writing.promise;
    },
  });
  install.click();
  await flush();
  emit(runId, { phase: 'commit' });
  assert.equal(status.textContent, 'Finishing...');
  assert.equal(cancel.disabled, true);
  writing.resolve({ operationId: 'op-1' });
  await flush();
  await flush();
  assert.equal(prompt.open, false);
});

test('a commit whose result is cut off closes the review as done', async () => {
  const code = 'BACKEND_OUTPUT_TRUNCATED_AFTER_COMMIT';
  let done = 0;
  const { prompt, install } = openReview({
    onInstall: async () => {
      throw { code };
    },
    onDone: async () => {
      done += 1;
    },
  });
  install.click();
  await flush();
  await flush();
  assert.equal(done, 1);
  assert.equal(prompt.open, false, 'an open review could install the mod twice');
  assert.equal(lastToast().textContent, messageFor(code));
});

test('a failed install keeps the review open and its granted approvals', async () => {
  const attempts = [];
  const { prompt, install, status } = openReview({
    onInstall: async (approvals) => {
      attempts.push(approvals);
      if (attempts.length === 1) {
        throw { code: 'APPROVAL_REQUIRED' };
      }
      if (attempts.length === 2) {
        throw { code: 'CONFLICT' };
      }
      return null;
    },
  });
  install.click();
  await flush();
  await flush();
  findByTestId(prompt, 'ask-allow').click();
  await flush();
  await flush();
  assert.equal(status.textContent, messageFor('CONFLICT'));
  assert.equal(install.disabled, false, 'the reader can try again');
  install.click();
  await flush();
  await flush();
  assert.deepEqual(attempts[2], { native: false, executables: ['bin/patch.exe'] });
});

test('closing the review before the write starts prevents the write', async () => {
  const listening = deferred();
  let installs = 0;
  const { review, install } = openReview({
    listening,
    onInstall: async () => {
      installs += 1;
    },
  });
  install.click();
  await flush();
  review.close();
  listening.resolve();
  await flush();
  await flush();
  assert.equal(installs, 0);
});

test('closing the review during a write still completes it', async () => {
  const writing = deferred();
  let done = 0;
  const { review, install } = openReview({
    onInstall: () => writing.promise,
    onDone: async () => {
      done += 1;
    },
  });
  install.click();
  await flush();
  review.close();
  writing.resolve({ operationId: 'op-1' });
  await flush();
  await flush();
  assert.equal(done, 1);
  assert.equal(lastToast().textContent, 'Install done');
});

test('a commit whose result is cut off still forgets the link', async () => {
  const document = installDom();
  const calls = [];
  installWindow({
    raw: true,
    invoke: async (_command, { request }) => {
      calls.push([request.op, request.handle]);
      if (request.op === 'plan_direct') {
        return { ...PLAN, fomod: null };
      }
      if (request.op === 'install_nxm_direct') {
        throw { code: 'BACKEND_OUTPUT_TRUNCATED_AFTER_COMMIT' };
      }
      return null;
    },
  });
  await openNxmDirect('nxm-5', {
    ctx: { gameId: 'demo', path: 'C:/game' },
    host: document.createElement('div'),
    hooks: {},
    launchUndo: null,
    onSettled: async () => {},
    onError: (message) => assert.fail(message),
  });
  const prompt = findByTestId(document.body, 'prompt');
  findByTestId(prompt, 'nxm-direct-install').click();
  await flush();
  await flush();
  assert.equal(prompt.open, false);
  assert.deepEqual(
    calls.filter(([op]) => op === 'dismiss'),
    [['dismiss', 'nxm-5']],
    'Rust keeps the link when the install result is an error',
  );
});

test('a plan names the settings file that stays with the player', () => {
  const { prompt, install } = openReview({
    plan: { operations: [], blockers: [], kept_settings: ['config/a.cfg'] },
  });
  assert.match(prompt.textContent, /This plan writes no files\..*Keeps your config\/a\.cfg/);
  assert.equal(install.disabled, false);
});
