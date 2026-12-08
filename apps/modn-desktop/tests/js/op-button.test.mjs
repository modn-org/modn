import assert from 'node:assert/strict';
import test from 'node:test';

import { createOperationButton } from '../../ui/js/op-button.js';
import {
  deferred,
  findAllByClass,
  findByTestId,
  find,
  flush,
  installDom,
  installWindow,
  lastToast,
  toastHost,
} from './support/fake-dom.mjs';

function makeButton(overrides = {}) {
  const document = installDom();
  const askHost = document.body;
  const button = createOperationButton({
    label: 'Install',
    action: 'Install',
    ask: true,
    ...overrides,
  });
  document.body.append(button.element);
  return { button, askHost, document };
}

function makeRefusingButton(approval = { nativeInjector: true, executables: [], complete: true }) {
  installWindow();
  return makeButton({
    run: async () => {
      throw { code: 'APPROVAL_REQUIRED', approval };
    },
  });
}

test('the progress fill paints inside the button', async () => {
  let emit = null;
  installWindow({
    listen: async (_event, callback) => {
      emit = callback;
      return () => {};
    },
  });
  let runId = '';
  const writing = deferred();
  const { button } = makeButton({
    run: async (args) => {
      runId = args.runId;
      return writing.promise;
    },
  });
  const running = button.start();
  await flush();
  assert.equal(button.element.childElementCount, 1, 'the wrapper must hold only the button');
  const track = findAllByClass(button.button, 'modn-op__progress');
  assert.equal(track.length, 1, 'the progress track must sit inside the button');
  assert.equal(track[0].getAttribute('aria-hidden'), 'true');
  emit({ payload: { runId, event: { phase: 'download', bytes: 42, total: 100 } } });
  assert.equal(button.button.textContent, 'Cancel · 42 %');
  assert.equal(track[0].parentNode, button.button, 'a label update must keep the track');
  emit({ payload: { runId, event: { phase: 'extract' } } });
  assert.equal(button.button.textContent, 'Cancel · extract');
  assert.equal(findAllByClass(button.button, 'modn-op__progress').length, 1);
  writing.resolve({ operationId: 'op-1' });
  await running;
});

test('reserves the run before the first await', async () => {
  installWindow();
  const preparing = deferred();
  let runs = 0;
  const { button } = makeButton({
    prepare: () => preparing.promise,
    run: async () => {
      runs += 1;
      return { operationId: 'op-1' };
    },
  });
  const first = button.start();
  assert.equal(button.button.dataset.state, 'preparing');
  assert.equal(button.button.textContent, 'Preparing…');
  assert.equal(button.button.disabled, true);
  const second = button.start();
  preparing.resolve({});
  await Promise.all([first, second]);
  assert.equal(runs, 1, 'a second click during prepare must not start another run');
});

test('records an early cancel and skips the write', async () => {
  const progress = deferred();
  const cancelled = [];
  installWindow({
    invoke: async (command, args) => {
      if (command === 'cancel_run') {
        cancelled.push(args);
      }
      return {};
    },
    listen: () => progress.promise,
  });
  let runs = 0;
  const { button } = makeButton({
    run: async () => {
      runs += 1;
      return { operationId: 'op-1' };
    },
  });
  const running = button.start();
  await flush();
  assert.equal(button.button.textContent, 'Cancel');
  assert.equal(button.button.disabled, false);
  button.button.click();
  assert.equal(button.button.textContent, 'Cancelling…');
  assert.deepEqual(cancelled, [], 'cancel_run must wait until the write is registered');
  assert.equal(runs, 0, 'the write must not start after an early cancel');
  progress.resolve(() => {});
  await running;
  assert.equal(runs, 0);
  assert.equal(button.button.dataset.state, 'idle');
  assert.equal(lastToast().textContent, 'Cancelled. Nothing changed.');
});

test('cancels the registered run after the write starts', async () => {
  const cancelled = [];
  installWindow({
    invoke: async (command, args) => {
      if (command === 'cancel_run') {
        cancelled.push(args.runId);
      }
      return {};
    },
  });
  const writing = deferred();
  let runId = '';
  const { button } = makeButton({
    run: async (args) => {
      runId = args.runId;
      return writing.promise;
    },
  });
  const running = button.start();
  await flush();
  button.button.click();
  await flush();
  assert.deepEqual(cancelled, [runId], 'a running write receives cancel_run');
  assert.equal(button.button.textContent, 'Cancelling…');
  writing.resolve({ operationId: 'op-2' });
  await running;
  assert.equal(button.button.dataset.state, 'idle');
});

test('a destroyed button ignores its settled run', async () => {
  let unlistenCount = 0;
  installWindow({
    listen: async () => () => {
      unlistenCount += 1;
    },
  });
  const writing = deferred();
  const { button } = makeButton({ run: () => writing.promise });
  const running = button.start();
  await flush();
  button.destroy();
  writing.resolve({ operationId: 'op-3' });
  await running;
  assert.equal(unlistenCount, 1);
  assert.equal(toastHost(), null, 'a destroyed run must not toast');
  assert.equal(button.element.parentNode, null);
});

test('one Allow approves the native injector and every planned executable', async () => {
  installWindow();
  const calls = [];
  let planCalls = 0;
  const { button, askHost } = makeButton({
    plan: async () => {
      planCalls += 1;
      return {
        approval: {
          required: true,
          uncovered: {
            native_injector: true,
            executables: ['C:/game/bin/tool.exe'],
          },
        },
      };
    },
    run: async ({ approvals }) => {
      calls.push(approvals);
      if (calls.length === 1) {
        throw {
          code: 'APPROVAL_REQUIRED',
          message: 'approval required',
          approval: { nativeInjector: true, executables: [], complete: false },
        };
      }
      return { operationId: 'op-4' };
    },
  });
  await button.start();
  assert.equal(calls.length, 1);
  assert.equal(planCalls, 1, 'an incomplete refusal must read the plan');
  assert.ok(findByTestId(askHost, 'ask-allow'), 'the ask must render in the prompt layer');
  assert.match(askHost.textContent, /native injector/);
  assert.match(askHost.textContent, /C:\/game\/bin\/tool\.exe/);
  findByTestId(askHost, 'ask-allow').click();
  await flush();
  assert.equal(calls.length, 2, 'one Allow retries the write once');
  assert.deepEqual(calls[1], {
    native: true,
    executables: ['C:/game/bin/tool.exe'],
  });
});

test('a second refusal asks only for the new grant and keeps the union on retry', async () => {
  installWindow();
  const calls = [];
  const { button, askHost } = makeButton({
    run: async ({ approvals }) => {
      calls.push(approvals);
      if (calls.length === 1) {
        throw {
          code: 'APPROVAL_REQUIRED',
          approval: {
            nativeInjector: true,
            executables: ['C:/tools/one.exe'],
            complete: true,
          },
        };
      }
      if (calls.length === 2) {
        throw {
          code: 'APPROVAL_REQUIRED',
          approval: {
            nativeInjector: false,
            executables: ['C:/tools/two.exe'],
            complete: true,
          },
        };
      }
      return { operationId: 'op-5' };
    },
  });
  await button.start();
  findByTestId(askHost, 'ask-allow').click();
  await flush();
  assert.equal(calls.length, 2);
  assert.deepEqual(
    findAllByClass(askHost, 'modn-approval__path').map((path) => path.textContent),
    ['C:/tools/two.exe'],
    'the second ask names only the executable it adds',
  );
  assert.equal(
    findAllByClass(askHost, 'modn-approval__question')
      .some((line) => line.textContent.includes('native injector')),
    false,
    'the second ask omits the native permission already granted',
  );
  findByTestId(askHost, 'ask-allow').click();
  await flush();
  assert.equal(calls.length, 3);
  assert.deepEqual(calls[1], {
    native: true,
    executables: ['C:/tools/one.exe'],
  });
  assert.deepEqual(
    calls[2],
    {
      native: true,
      executables: ['C:/tools/one.exe', 'C:/tools/two.exe'],
    },
    'a retry must resend every grant made during this operation',
  );
  button.button.click();
  await flush();
  assert.equal(calls.length, 4);
  assert.deepEqual(
    calls[3],
    { native: false, executables: [] },
    'a new operation must start with no grants',
  );
});

test('the ask lists each executable and the native permission separately', async () => {
  installWindow();
  const { button, askHost } = makeButton({
    run: async () => {
      throw {
        code: 'APPROVAL_REQUIRED',
        approval: {
          nativeInjector: true,
          executables: ['C:/tools/one.exe', 'C:/tools/two.exe'],
          complete: true,
        },
      };
    },
  });
  await button.start();
  const lines = findAllByClass(askHost, 'modn-approval__question');
  const nativeLine = lines.find((line) => line.textContent.includes('native injector'));
  assert.ok(nativeLine, 'the native permission needs its own line');
  assert.doesNotMatch(nativeLine.textContent, /one\.exe/, 'paths must not share that line');
  const paths = findAllByClass(askHost, 'modn-approval__path');
  assert.deepEqual(
    paths.map((path) => path.textContent),
    ['C:/tools/one.exe', 'C:/tools/two.exe'],
  );
});

test('an oversized result after the commit counts as a completed operation', async () => {
  const code = 'BACKEND_OUTPUT_TRUNCATED_AFTER_COMMIT';
  installWindow();
  let settled = 0;
  const { button } = makeButton({
    onSettled: () => {
      settled += 1;
    },
    run: async () => {
      throw { code };
    },
  });
  await button.start();
  assert.equal(button.button.dataset.state, 'idle');
  assert.equal(lastToast().textContent, 'Done. Refresh to see the result.');
  assert.equal(settled, 1, `${code} must refresh like a commit`);
});

test('a result without operationId gets no Undo action', async () => {
  installWindow();
  const { button } = makeButton({
    run: async () => ({ package_id: 'pkg-1', operation_id: 'op-legacy' }),
  });
  await button.start();
  assert.equal(lastToast().textContent, 'Install done');
  assert.equal(findByTestId(toastHost(), 'toast-undo'), null);
  assert.ok(find(toastHost(), (node) => node.dataset.testid === 'toast'));
});

test('a result with operationId binds the toast Undo', async () => {
  installWindow();
  const { button } = makeButton({
    run: async () => ({ operationId: 'op-7' }),
  });
  await button.start();
  assert.ok(findByTestId(toastHost(), 'toast-undo'), 'a bound result offers Undo');
});

test('a settling button keeps its clicks and offers Undo after onSettled', async () => {
  installWindow();
  const settling = deferred();
  const undone = [];
  let settled = 0;
  const { button } = makeButton({
    onSettled: async () => {
      settled += 1;
      await settling.promise;
    },
    runUndo: async (args) => {
      undone.push(args);
      return {};
    },
    run: async () => ({ operationId: 'op-settle' }),
  });
  const running = button.start();
  await flush();
  assert.equal(button.button.dataset.state, 'settling');
  assert.equal(button.button.disabled, true, 'a settling button cannot start another run');
  assert.equal(settled, 1);
  assert.equal(toastHost(), null, 'Undo must wait until the operation has settled');
  button.button.click();
  assert.equal(button.button.dataset.state, 'settling', 'a click during settling is ignored');
  settling.resolve();
  await running;
  assert.equal(button.button.dataset.state, 'idle');
  const undo = findByTestId(toastHost(), 'toast-undo');
  assert.ok(undo, 'Undo appears only after settling');
  undo.click();
  await flush();
  assert.equal(undone.length, 1, 'the Undo click is not dropped');
  assert.equal(undone[0].operationId, 'op-settle');
});

test('progress events cannot overwrite Cancelling or Finishing', async () => {
  let emit = null;
  installWindow({ listen: async (_event, callback) => { emit = callback; return () => {}; } });
  const writing = deferred();
  let runId = '';
  const { button } = makeButton({
    run: async (args) => {
      runId = args.runId;
      return writing.promise;
    },
  });
  const running = button.start();
  await flush();
  emit({ payload: { runId, event: { phase: 'download', bytes: 1, total: 4 } } });
  assert.equal(button.button.textContent, 'Cancel · 25 %');
  button.button.click();
  await flush();
  assert.equal(button.button.textContent, 'Cancelling…');
  emit({ payload: { runId, event: { phase: 'extract' } } });
  assert.equal(button.button.textContent, 'Cancelling…', 'a non-commit event cannot reopen Cancel');
  emit({ payload: { runId, event: { phase: 'commit' } } });
  assert.equal(button.button.dataset.state, 'finishing');
  assert.equal(button.button.textContent, 'Finishing...');
  emit({ payload: { runId, event: { phase: 'download', bytes: 3, total: 4 } } });
  assert.equal(button.button.textContent, 'Finishing...', 'Finishing ignores later progress');
  writing.resolve({ operationId: 'op-progress' });
  await running;
});

test('a failed cancel returns a running write to Cancel', async () => {
  installWindow({
    invoke: async (command) => {
      if (command === 'cancel_run') {
        throw new Error('cancel failed');
      }
      return {};
    },
  });
  const writing = deferred();
  const { button } = makeButton({
    run: async () => writing.promise,
  });
  const running = button.start();
  await flush();
  button.button.click();
  await flush();
  assert.equal(button.button.dataset.state, 'running');
  assert.equal(button.button.textContent, 'Cancel');
  assert.equal(button.button.disabled, false);
  writing.resolve({});
  await running;
});

test('a failed cancel cannot reopen a finishing run', async () => {
  const failing = deferred();
  let emit = null;
  installWindow({
    invoke: async (command) => {
      if (command === 'cancel_run') return failing.promise;
      return {};
    },
    listen: async (_event, callback) => { emit = callback; return () => {}; },
  });
  const writing = deferred();
  let runId = '';
  const { button } = makeButton({
    run: async (args) => {
      runId = args.runId;
      return writing.promise;
    },
  });
  const running = button.start();
  await flush();
  button.button.click();
  await flush();
  assert.equal(button.button.dataset.state, 'cancelling');
  emit({ payload: { runId, event: { phase: 'commit' } } });
  assert.equal(button.button.dataset.state, 'finishing');
  failing.reject(new Error('cancel failed'));
  await flush();
  assert.equal(button.button.dataset.state, 'finishing', 'a late cancel failure cannot reopen Cancel');
  assert.equal(button.button.textContent, 'Finishing...');
  assert.equal(button.button.disabled, true);
  writing.resolve({ operationId: 'op-late' });
  await running;
});

test('an approval refusal with nothing to ask about reports an error', async () => {
  const { button, askHost } = makeRefusingButton({ nativeInjector: false, executables: [] });
  await button.start();
  assert.equal(findByTestId(askHost, 'ask-allow'), null, 'an empty ask must not open');
  assert.equal(button.button.dataset.state, 'idle');
  assert.equal(
    lastToast().textContent,
    'Modn could not read the approval request. Run the operation again.',
  );
});

test('start, reset and setBlocked close an open approval ask', async () => {
  for (const action of ['start', 'reset', 'setBlocked']) {
    const { button, askHost } = makeRefusingButton();
    await button.start();
    assert.ok(findByTestId(askHost, 'ask-allow'), `${action} begins with an ask`);
    if (action === 'start') {
      await button.start({ run: async () => ({ operationId: 'op-new' }) });
    } else if (action === 'reset') {
      button.reset();
    } else {
      button.setBlocked('This mod cannot install.');
    }
    assert.equal(findByTestId(askHost, 'ask-allow'), null, `${action} closes the ask`);
    assert.equal(button.button.dataset.state, action === 'setBlocked' ? 'blocked' : 'idle');
  }
});
