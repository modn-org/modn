import assert from 'node:assert/strict';
import test from 'node:test';

import { createOperationRuntime } from '../../ui/js/operation-runtime.js';
import {
  deferred,
  findByTestId,
  flush,
  installDom,
  installWindow,
  lastToast,
  toastHost,
} from './support/fake-dom.mjs';

function makeRuntime(overrides = {}) {
  installDom();
  let emit = null;
  const cancelled = [];
  installWindow({
    raw: true,
    listen: async (_event, callback) => {
      emit = callback;
      return () => {};
    },
    invoke: async (_command, args) => {
      cancelled.push(args.request.runId);
      return null;
    },
  });
  const states = [];
  const notices = [];
  const runtime = createOperationRuntime({
    label: 'Install',
    action: 'Install',
    run: async () => ({ operationId: 'op-1' }),
    render: (state) => states.push(state.name),
    notify: (message) => notices.push(message),
    ...overrides,
  });
  return {
    runtime,
    states,
    notices,
    cancelled,
    emit: (runId, event) => emit({ payload: { runId, event } }),
  };
}

test('a committed run reports each state and commits before it settles', async () => {
  const order = [];
  const { runtime, states, notices } = makeRuntime({
    onCommitted: () => order.push('committed'),
    onSettled: async () => order.push('settled'),
  });
  await runtime.start();
  assert.deepEqual(states, ['preparing', 'running', 'running', 'settling', 'idle']);
  assert.deepEqual(order, ['committed', 'settled']);
  assert.deepEqual(notices, [], 'a commit uses the done toast');
  assert.ok(findByTestId(toastHost(), 'toast-undo'));
});

test('a view that cannot undo gets a plain done toast', async () => {
  const { runtime } = makeRuntime({ offerUndo: false });
  await runtime.start();
  assert.equal(lastToast().textContent, 'Install done');
  assert.equal(findByTestId(toastHost(), 'toast-undo'), null);
});

test('cancel stops a write once and reports through notify', async () => {
  const writing = deferred();
  let committed = 0;
  const { runtime, notices, cancelled } = makeRuntime({
    run: () => writing.promise,
    onCommitted: () => {
      committed += 1;
    },
  });
  const running = runtime.start();
  await flush();
  const { runId } = runtime.state();
  await runtime.cancel();
  await runtime.cancel();
  assert.equal(runtime.state().name, 'cancelling');
  assert.deepEqual(cancelled, [runId]);
  writing.reject({ code: 'CANCELLED' });
  await running;
  assert.deepEqual(notices, ['Cancelled. Nothing changed.']);
  assert.equal(committed, 0);
  assert.equal(runtime.state().name, 'idle');
});

test('a finishing run ignores cancel', async () => {
  const writing = deferred();
  const { runtime, cancelled, emit } = makeRuntime({ run: () => writing.promise });
  const running = runtime.start();
  await flush();
  emit(runtime.state().runId, { phase: 'commit' });
  await runtime.cancel();
  assert.equal(runtime.state().name, 'finishing');
  assert.deepEqual(cancelled, []);
  writing.resolve(null);
  await running;
});

test('the view opens the approval ask and Allow resends with the grant', async () => {
  const attempts = [];
  let asked = null;
  const { runtime } = makeRuntime({
    ask: true,
    plan: async () => ({ approval: { uncovered: { executables: ['a.exe'] } } }),
    openAsk: (added, onAllow) => {
      asked = { added, onAllow };
      return () => {};
    },
    run: async ({ approvals }) => {
      attempts.push(approvals);
      if (attempts.length === 1) {
        throw { code: 'APPROVAL_REQUIRED' };
      }
      return null;
    },
  });
  await runtime.start();
  assert.equal(runtime.state().name, 'asking');
  assert.deepEqual(asked.added, { native: false, executables: ['a.exe'] });
  asked.onAllow();
  await flush();
  await flush();
  assert.deepEqual(attempts[1], { native: false, executables: ['a.exe'] });
});
