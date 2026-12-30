import assert from 'node:assert/strict';
import test from 'node:test';

import { deferred, findAllByClass, findByTestId, fire, flush } from './support/fake-dom.mjs';
import { ENTRY, PACKAGE, page } from './support/mod-page.mjs';

const HOSTILE = '<img src=x onerror=alert(1)><b>[link](https://example.com)</b>';
const PLAN = {
  plan: {
    operations: [
      { destination: 'Mods/alpha/main.lua', bytes: 1536 },
      { destination: 'Mods/alpha/art.png', bytes: 512 },
    ],
  },
};

async function open(id, options) {
  const view = await page(options);
  findByTestId(view.root, `tab-${id}`).click();
  await flush();
  return view;
}

const count = (calls, command) => calls.filter((call) => call.command === command).length;
const texts = (node) => node.children.map((child) => child.textContent);

test('the page opens on the description and reads nothing for the other tabs', async () => {
  const { root, calls } = await page({ entries: [ENTRY] });
  const tabs = findAllByClass(root, 'modn-details__tab');
  assert.deepEqual(tabs.map((tab) => tab.textContent), [
    'Description',
    'Requirements',
    'Files',
    'History',
  ]);
  assert.deepEqual(tabs.map((tab) => tab.getAttribute('aria-selected')), [
    'true',
    'false',
    'false',
    'false',
  ]);
  const panels = findAllByClass(root, 'modn-details__panel');
  assert.deepEqual(panels.map((panel) => panel.hidden), [false, true, true, true]);
  panels.forEach((panel, index) => {
    assert.equal(tabs[index].getAttribute('aria-controls'), panel.id);
    assert.equal(panel.getAttribute('aria-labelledby'), tabs[index].id);
  });
  assert.equal(count(calls, 'plan_install'), 0);
  assert.equal(count(calls, 'history'), 0);
});

test('the arrow keys move between the tabs, and only a click opens one', async () => {
  const { root, calls } = await page({ entries: [ENTRY] });
  const [first, second, , last] = findAllByClass(root, 'modn-details__tab');
  const list = findAllByClass(root, 'modn-details__tabs')[0];
  const press = (key) => fire(list, 'keydown', { key, preventDefault() {} });
  assert.deepEqual([first.tabIndex, second.tabIndex], [0, -1]);
  first.focus();
  press('ArrowLeft');
  assert.equal(document.activeElement, last);
  press('ArrowRight');
  assert.equal(document.activeElement, first);
  press('ArrowRight');
  assert.equal(document.activeElement, second);
  press('End');
  assert.equal(document.activeElement, last);
  assert.equal(count(calls, 'history'), 0);
  last.click();
  assert.equal(last.getAttribute('aria-selected'), 'true');
  assert.deepEqual([first.tabIndex, last.tabIndex], [-1, 0]);
  assert.equal(count(calls, 'history'), 1);
});

test('catalog text stays text in every tab', async () => {
  const entry = {
    ...ENTRY,
    name: HOSTILE,
    summary: HOSTILE,
    description: HOSTILE,
    dependencies: [HOSTILE],
    dependency_versions: { [HOSTILE]: HOSTILE },
  };
  const answers = { plan_install: { plan: { operations: [{ destination: HOSTILE, bytes: 1 }] } } };
  const { root } = await open('files', { entries: [entry], answers });
  const nodes = [];
  const visit = (node) => {
    nodes.push(node);
    node.children.forEach(visit);
  };
  visit(root);
  assert.equal(nodes.filter((node) => ['IMG', 'B'].includes(node.tagName)).length, 0);
  assert.equal(nodes.filter((node) => 'innerHTML' in node).length, 0);
  assert.equal(findByTestId(root, 'details-description').textContent, HOSTILE);
  assert.equal(findAllByClass(root, 'modn-files__path')[0].textContent, HOSTILE);
  assert.match(findAllByClass(root, 'modn-details__requirements')[0].textContent, /^<img src=x/);
});

test('each requirement shows its rule and state, and links to its page', async () => {
  const entry = {
    ...ENTRY,
    dependencies: ['base', 'extra', 'gone'],
    dependency_versions: { base: '>=1.2.0' },
  };
  const { root, text } = await open('requirements', {
    entries: [
      { ...ENTRY, bucket: 'other', id: 'gone', name: 'Another bucket' },
      { ...ENTRY, id: 'base', name: 'Base Library' },
      { ...ENTRY, id: 'extra', name: 'Extra' },
      entry,
    ],
    packages: [{ ...PACKAGE, catalog: { bucket: 'main', mod_id: 'base' } }],
  });
  assert.equal(text('tab-requirements'), 'Requirements (3)');
  const rows = findAllByClass(root, 'modn-details__requirements')[0].children;
  assert.deepEqual(
    rows.map((row) => [...texts(row.children[0]), row.children[1].textContent]),
    [
      ['Base Library', 'Version >=1.2.0', 'Installed 1.0.0'],
      ['Extra', 'Any version', 'Not installed'],
      ['gone', 'Any version', 'Not in this bucket'],
    ],
  );
  assert.equal(rows[0].children[0].children[0].href, '#/game/demo/mod/base?path=C%3A%2Fgame');
  assert.equal(rows[2].children[0].children[0].href, undefined);
});

test('a mod without requirements says so', async () => {
  const { text } = await open('requirements', { entries: [{ ...ENTRY, dependencies: [] }] });
  assert.equal(text('requirements-note'), 'This mod needs no other mod.');
  assert.equal(text('tab-requirements'), 'Requirements');
});

test('the files of a new mod come from one read of the install plan', async () => {
  const { root, calls, text } = await open('files', {
    entries: [ENTRY],
    answers: { plan_install: PLAN },
  });
  assert.equal(text('files-status'), 'An install writes 2 files · 2 KiB.');
  assert.deepEqual(findByTestId(root, 'files-list').children.map(texts), [
    ['Mods/alpha/main.lua', '1.5 KiB'],
    ['Mods/alpha/art.png', '512 B'],
  ]);
  findByTestId(root, 'tab-description').click();
  findByTestId(root, 'tab-files').click();
  findByTestId(root, 'details-plan').click();
  await flush();
  assert.equal(count(calls, 'plan_install'), 1);
  assert.equal(findAllByClass(document.body, 'modn-review__row').length, 2);
});

test('a blocked plan shows its reasons in the tab and in the review', async () => {
  const { root, text } = await open('files', {
    entries: [ENTRY],
    answers: { plan_install: { ...PLAN, blockers: [{ code: 'DESTINATION_EXISTS' }] } },
  });
  assert.equal(text('files-status'), 'Modn blocked this plan.');
  const [reason] = findAllByClass(root, 'modn-files__blocker');
  findByTestId(root, 'details-plan').click();
  await flush();
  assert.equal(
    reason.textContent,
    findAllByClass(document.body, 'modn-review__blocker')[0].textContent,
  );
});

test('a failed read of the plan shows why, and the next visit reads again', async () => {
  let failing = true;
  const { root, text } = await open('files', {
    entries: [ENTRY],
    answers: {
      plan_install: () => {
        if (failing) throw { code: 'NETWORK_ERROR' };
        return PLAN;
      },
    },
  });
  const status = findByTestId(root, 'files-status');
  assert.equal(status.classList.contains('modn-status--error'), true);
  failing = false;
  findByTestId(root, 'tab-files').click();
  await flush();
  assert.equal(text('files-status'), 'An install writes 2 files · 2 KiB.');
  assert.equal(status.classList.contains('modn-status--error'), false);
});

test('the files of an installed mod are the ones that Modn owns', async () => {
  const files = [{ destination: 'Mods/alpha.lua', bytes: 3 * 1024 * 1024 }];
  const own = await open('files', { packages: [{ ...PACKAGE, files, directories: ['Mods/kit'] }] });
  assert.equal(own.text('files-status'), 'Modn owns 1 file · 3 MiB.');
  assert.deepEqual(findByTestId(own.root, 'files-list').children.map(texts), [
    ['Mods/alpha.lua', '3 MiB'],
    ['Mods/kit/'],
  ]);
  assert.equal(count(own.calls, 'plan_install'), 0);
  assert.equal(findByTestId(own.root, 'details-plan').hidden, true, 'no release has a plan');
});

test('the history loads once and keeps its tab after an undo', async () => {
  const undo = deferred();
  const { root, calls } = await open('history', {
    entries: [ENTRY],
    packages: [PACKAGE],
    answers: {
      history: [{ id: 'op-1', kind: 'install', packages: [{ mod_id: 'alpha' }] }],
      undo: () => undo.promise,
    },
  });
  const button = findByTestId(root, 'history-undo');
  button.click();
  await flush();
  findByTestId(root, 'tab-files').click();
  findByTestId(root, 'tab-history').click();
  await flush();
  assert.equal(count(calls, 'history'), 1);
  assert.equal(findByTestId(root, 'history-undo'), button, 'the running row stays');
  undo.resolve({ operation_id: 'op-2' });
  await flush(60);
  assert.equal(count(calls, 'history'), 2, 'the page loads again after the undo');
  assert.equal(findByTestId(root, 'tab-history').getAttribute('aria-selected'), 'true');
  assert.equal(findByTestId(root, 'details-history').hidden, false);
});

test('a page that cannot load keeps the history and claims nothing else', async () => {
  const { root, text } = await open('history', {
    entries: [ENTRY],
    answers: {
      list_packages: () => {
        throw { code: 'STATE_ERROR' };
      },
    },
  });
  assert.equal(text('details-description'), 'Mod details are unavailable.');
  assert.equal(text('details-history-empty'), 'No operations for this mod yet.');
  findByTestId(root, 'tab-files').click();
  await flush();
  assert.equal(text('files-status'), 'Modn has no file list for this mod.');
  assert.equal(text('requirements-note'), 'Modn does not know the requirements of this mod.');
});
