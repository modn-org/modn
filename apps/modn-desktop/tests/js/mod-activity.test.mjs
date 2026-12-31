import assert from 'node:assert/strict';
import test from 'node:test';

import { deferred, findAllByClass, findByTestId, flush, toastHost } from './support/fake-dom.mjs';
import { ENTRY, openTab, PACKAGE, page } from './support/mod-page.mjs';

const UPDATED = { ...PACKAGE, version: '2.0.0', archive_blake3: 'new' };
const action = (root) => findByTestId(root, 'op-button');
const pin = (root) => findByTestId(root, 'tile-pin');
const lastText = () => toastHost().children.at(-1).children[0].textContent;

/** Opens the page, runs its main action, and offers that Undo in a toast. */
async function afterWrite({ before, after, answers = {} }) {
  const waits = {};
  const wait = (command) => () => (waits[command] = deferred()).promise;
  let packages = before;
  const view = await page({
    entries: [ENTRY],
    answers: {
      list_packages: () => packages,
      undo: wait('undo'),
      install_mod: wait('install_mod'),
      update: { operationId: 'op-1' },
      uninstall: { operationId: 'op-1' },
      ...answers,
    },
  });
  packages = after;
  action(view.root).click();
  await flush();
  return {
    ...view,
    waits,
    setPackages: (next) => (packages = next),
    async undo() {
      findByTestId(toastHost(), 'toast-undo').click();
      await flush();
    },
  };
}

test('Pin waits for an Undo from the toast, and the page then shows the result', async () => {
  const view = await afterWrite({ before: [PACKAGE], after: [UPDATED] });
  assert.equal(view.text('details-state'), 'Installed 2.0.0');
  await view.undo();
  assert.equal(pin(view.root).disabled, true);
  assert.equal(findByTestId(view.root, 'toast-undo-button').dataset.state, 'running');

  view.setPackages([PACKAGE]);
  view.waits.undo.resolve({});
  await flush();
  assert.equal(view.text('details-state'), 'Installed 1.0.0 · Update to 2.0.0 available');
  assert.equal(pin(view.root).disabled, false);
  assert.equal(findByTestId(view.root, 'toast-undo-button'), null);
});

test('a refused Undo from the toast says why and frees Pin', async () => {
  const view = await afterWrite({ before: [PACKAGE], after: [UPDATED] });
  await view.undo();
  view.waits.undo.reject({ code: 'PACKAGE_PINNED' });
  await flush();
  assert.equal(lastText(), 'This package is pinned and cannot change.');
  assert.equal(pin(view.root).disabled, false);
});

test('a refusal shows on its button and not also in a toast', async () => {
  const { root } = await page({
    entries: [ENTRY],
    answers: {
      install_mod: () => {
        throw { code: 'CONFLICT' };
      },
    },
  });
  action(root).click();
  await flush();
  assert.equal(action(root).dataset.state, 'blocked');
  assert.equal(toastHost()?.children.length ?? 0, 0);
});

async function askedByUndo() {
  const view = await afterWrite({ before: [PACKAGE], after: [UPDATED] });
  await view.undo();
  view.waits.undo.reject({
    code: 'APPROVAL_REQUIRED',
    approval: { nativeInjector: true, executables: [], complete: true },
  });
  await flush();
  return { ...view, asked: () => findAllByClass(document.body, 'modn-approval').length };
}

test('the question of a toast Undo closes when the user leaves the page', async () => {
  const view = await askedByUndo();
  assert.equal(view.asked(), 1);
  assert.equal(pin(view.root).disabled, true);
  view.controller.abort();
  assert.equal(view.asked(), 0);
  assert.equal(findByTestId(view.root, 'toast-undo-button'), null);
});

test('the question of an Undo in the history closes when the user leaves the page', async () => {
  const { root, controller } = await openTab('history', {
    entries: [ENTRY],
    packages: [PACKAGE],
    answers: {
      history: [
        {
          id: 'op-1',
          kind: 'install',
          installation: 'C:/game',
          packages: [{ mod_id: 'alpha', after: 'pkg-1' }],
        },
      ],
      undo: () => {
        throw {
          code: 'APPROVAL_REQUIRED',
          approval: { nativeInjector: true, executables: [], complete: true },
        };
      },
    },
  });
  const asked = () => findAllByClass(document.body, 'modn-approval').length;
  findByTestId(root, 'history-undo').click();
  await flush();
  assert.equal(asked(), 1);
  controller.abort();
  assert.equal(asked(), 0);
});

test('an Undo that the user allowed goes on after the user leaves the page', async () => {
  const view = await askedByUndo();
  findByTestId(document.body, 'ask-allow').click();
  await flush();
  view.controller.abort();
  view.waits.undo.resolve({});
  await flush();
  assert.equal(lastText(), 'Undo done');
});

test('an Undo from the toast leaves the running action of the page alone', async () => {
  let refused = false;
  const uninstall = () => {
    if (refused) throw { code: 'CONFLICT' };
    return { operationId: 'op-1' };
  };
  const view = await afterWrite({ before: [UPDATED], after: [], answers: { uninstall } });
  const install = action(view.root);
  install.click();
  await view.undo();
  view.setPackages([UPDATED]);
  view.waits.undo.resolve({});
  await flush();
  assert.equal(action(view.root), install);
  assert.equal(install.dataset.state, 'running');

  view.waits.install_mod.reject({ code: 'ALREADY_INSTALLED' });
  await flush();
  assert.equal(view.text('details-state'), 'Installed 2.0.0', 'the page makes up the reload');
  assert.equal(lastText(), 'This package is already installed.');
  refused = true;
  action(view.root).click();
  await flush();
  assert.equal(action(view.root).dataset.state, 'blocked', 'the reload is made up only once');
});

test('an Undo from the toast still runs after the user leaves the page', async () => {
  const view = await afterWrite({ before: [PACKAGE], after: [UPDATED] });
  view.controller.abort();
  await view.undo();
  assert.equal(view.calls.at(-1).command, 'undo');
  assert.equal(view.calls.at(-1).args.operationId, 'op-1');
  const reads = view.calls.length;
  const [drawn] = view.root.children;
  view.waits.undo.resolve({});
  await flush();
  assert.equal(view.calls.length, reads, 'a page that is gone reads nothing');
  assert.equal(view.root.children[0], drawn, 'a page that is gone is not drawn again');
});

for (const [name, testId, command] of [
  ['Pin', 'tile-pin', 'set_pin'],
  ['Disable', 'mod-disable', 'disable_mod'],
]) {
  test(`${name} stays disabled when its write ends beside a running action`, async () => {
    const written = deferred();
    const update = deferred();
    const { root } = await page({
      entries: [ENTRY],
      packages: [PACKAGE],
      answers: { [command]: () => written.promise, update: () => update.promise },
    });
    const button = findByTestId(root, testId);
    button.click();
    action(root).click();
    written.resolve({});
    await flush();
    assert.equal(findByTestId(root, testId), button);
    assert.equal(button.disabled, true);
  });
}

test('the page does not take the focus back from another control', async () => {
  const pinned = deferred();
  const { root } = await page({
    entries: [ENTRY],
    packages: [PACKAGE],
    answers: { set_pin: () => pinned.promise },
  });
  const other = document.createElement('button');
  document.body.append(other);
  pin(root).focus();
  pin(root).click();
  other.focus();
  pinned.resolve({});
  await flush();
  assert.equal(document.activeElement, other);
});

test('an adoption keeps its button while an undo ends', async () => {
  const undone = deferred();
  const { root } = await openTab('history', {
    entries: [ENTRY],
    answers: {
      adopt_catalog: () => new Promise(() => {}),
      history: [
        { id: 'op-1', kind: 'install', installation: 'C:/game', packages: [{ mod_id: 'alpha' }] },
      ],
      undo: () => undone.promise,
    },
  });
  const adopt = findByTestId(root, 'details-adopt');
  adopt.click();
  findAllByClass(root, 'modn-history__entry')[0].children[1].children[0].click();
  await flush();
  undone.resolve({});
  await flush();
  assert.equal(findByTestId(root, 'details-adopt'), adopt);
});

test('Pin also waits when the Undo started before the page was drawn again', async () => {
  const view = await afterWrite({ before: [PACKAGE], after: [UPDATED] });
  const read = deferred();
  view.setPackages(read.promise);
  pin(view.root).click();
  await flush();
  assert.equal(pin(view.root), null);
  await view.undo();
  read.resolve([UPDATED]);
  await flush();
  assert.equal(pin(view.root).disabled, true);
  assert.equal(findByTestId(view.root, 'mod-disable').disabled, true);
});
