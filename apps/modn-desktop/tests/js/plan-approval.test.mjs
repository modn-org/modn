import assert from 'node:assert/strict';
import test from 'node:test';

import { createPlanReader, createPlanReview } from '../../ui/js/details/plan.js';
import { findByTestId, flush, installDom, installWindow } from './support/fake-dom.mjs';

const COVERED = { required: false, uncovered: { native_injector: false, executables: [] } };

async function approvalNote(report) {
  const document = installDom();
  installWindow({
    invoke: async (command) => (command === 'plan_install' ? report : {}),
  });
  const opener = createPlanReview(
    createPlanReader({ gameId: 'game', modId: 'top', path: 'C:/game' }).read,
  );
  document.body.append(opener);
  opener.click();
  await flush();
  return findByTestId(document.body, 'details-plan-approval').textContent;
}

test('the file plan names a dependency that needs native-code approval', async () => {
  const note = await approvalNote({
    package: 'main/game/top',
    plan: { operations: [] },
    approval: COVERED,
    unapproved_native_injectors: ['main/game/base'],
  });
  assert.equal(note, 'Approval needed: native code from main/game/base.');
});

test('the file plan names the selected mod and its dependency before the download', async () => {
  const note = await approvalNote({
    package: 'main/game/top',
    plan: null,
    approval: { required: true, uncovered: { native_injector: true, executables: [] } },
    unapproved_native_injectors: ['main/game/base', 'main/game/top'],
  });
  assert.equal(note, 'Approval needed: native code, native code from main/game/base.');
});

test('the file plan names the native code of the selected mod once', async () => {
  const note = await approvalNote({
    package: 'main/game/top',
    plan: { operations: [] },
    approval: { required: true, uncovered: { native_injector: true, executables: ['a.exe'] } },
    unapproved_native_injectors: ['main/game/top'],
  });
  assert.equal(note, 'Approval needed: native code, 1 executable.');
});

test('the file plan needs no approval when every native injector is approved', async () => {
  const note = await approvalNote({
    package: 'main/game/top',
    plan: { operations: [] },
    approval: COVERED,
    unapproved_native_injectors: [],
  });
  assert.equal(note, 'No approval needed.');
});
