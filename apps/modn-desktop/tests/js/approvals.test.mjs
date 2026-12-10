import assert from 'node:assert/strict';
import test from 'node:test';

import { renderAsk } from '../../ui/js/library/ask.js';
import { approvalsFrom } from '../../ui/js/library/approvals.js';
import { installDom } from './support/fake-dom.mjs';

const PLAN = {
  approval: {
    required: true,
    uncovered: {
      native_injector: true,
      executables: ['C:/game/bin/one.exe', 'C:/game/bin/two.exe'],
    },
  },
};

test('a missing refusal reads every capability from the plan', async () => {
  let planCalls = 0;
  const approvals = await approvalsFrom({ code: 'APPROVAL_REQUIRED' }, 'APPROVAL_REQUIRED', async () => {
    planCalls += 1;
    return PLAN;
  });
  assert.equal(planCalls, 1);
  assert.deepEqual(approvals, {
    native: true,
    executables: ['C:/game/bin/one.exe', 'C:/game/bin/two.exe'],
  });
});

test('a refusal that lacks planned executables keeps the plan paths', async () => {
  let planCalls = 0;
  const approvals = await approvalsFrom(
    {
      code: 'APPROVAL_REQUIRED',
      approval: { nativeInjector: true, executables: ['C:/game/bin/one.exe'], complete: false },
    },
    'APPROVAL_REQUIRED',
    async () => {
      planCalls += 1;
      return PLAN;
    },
  );
  assert.equal(planCalls, 1);
  assert.deepEqual(approvals, {
    native: true,
    executables: ['C:/game/bin/one.exe', 'C:/game/bin/two.exe'],
  });
});

test('a complete refusal skips the redundant plan dry run', async () => {
  let planCalls = 0;
  const approvals = await approvalsFrom(
    {
      code: 'APPROVAL_REQUIRED',
      approval: {
        nativeInjector: false,
        executables: ['C:/game/bin/one.exe'],
        complete: true,
      },
    },
    'APPROVAL_REQUIRED',
    async () => {
      planCalls += 1;
      return PLAN;
    },
  );
  assert.equal(planCalls, 0);
  assert.deepEqual(approvals, {
    native: false,
    executables: ['C:/game/bin/one.exe'],
  });
});

test('a native-only refusal with no executables still checks the plan for tools', async () => {
  let planCalls = 0;
  const approvals = await approvalsFrom(
    {
      code: 'NATIVE_INJECTOR_NOT_ALLOWED',
      approval: {
        nativeInjector: true,
        executables: [],
        complete: true,
      },
    },
    'NATIVE_INJECTOR_NOT_ALLOWED',
    async () => {
      planCalls += 1;
      return PLAN;
    },
  );
  assert.equal(planCalls, 1);
  assert.deepEqual(approvals, {
    native: true,
    executables: ['C:/game/bin/one.exe', 'C:/game/bin/two.exe'],
  });
});

test('a failing plan leaves the refusal data intact', async () => {
  const approvals = await approvalsFrom(
    {
      code: 'NATIVE_INJECTOR_NOT_ALLOWED',
      approval: { nativeInjector: true, executables: [], complete: false },
    },
    'NATIVE_INJECTOR_NOT_ALLOWED',
    async () => {
      throw new Error('plan failed');
    },
  );
  assert.deepEqual(approvals, { native: true, executables: [] });
});

test('no plan keeps only the refusal data', async () => {
  const approvals = await approvalsFrom(
    { approval: { nativeInjector: false, executables: ['C:/game/bin/one.exe'] } },
    'APPROVAL_REQUIRED',
    null,
  );
  assert.deepEqual(approvals, {
    native: false,
    executables: ['C:/game/bin/one.exe'],
  });
});

test('renderAsk opens nothing when no permission is requested', () => {
  installDom();
  let answered = 0;
  const count = () => {
    answered += 1;
  };
  assert.equal(renderAsk({ native: false, executables: [] }, count, count), null);
  assert.equal(renderAsk(null, count, count), null);
  assert.equal(document.body.childElementCount, 0, 'an empty ask must not open the prompt');
  assert.equal(answered, 0);
});
