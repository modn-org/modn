import assert from 'node:assert/strict';
import test from 'node:test';

import { deferred, findAllByClass, findByTestId, fire, flush } from './support/fake-dom.mjs';
import { countCalls, ENTRY, openTab, PACKAGE, page, texts } from './support/mod-page.mjs';

const HOSTILE = '<img src=x onerror=alert(1)><b>[link](https://example.com)</b>';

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
  assert.equal(countCalls(calls, 'plan_install'), 0);
  assert.equal(countCalls(calls, 'history'), 0);
});

test('the arrow keys move between the tabs, and only a click opens one', async () => {
  const { root, calls } = await page({ entries: [ENTRY] });
  const [first, second, , last] = findAllByClass(root, 'modn-details__tab');
  const list = findAllByClass(root, 'modn-details__tabs')[0];
  let kept = 0;
  const press = (key, held = {}) =>
    fire(list, 'keydown', { key, ...held, preventDefault: () => (kept += 1) });
  assert.equal(list.getAttribute('role'), 'tablist');
  assert.equal(list.getAttribute('aria-label'), 'Mod information');
  assert.deepEqual([first, last].map((tab) => tab.getAttribute('role')), ['tab', 'tab']);
  const panels = findAllByClass(root, 'modn-details__panel');
  assert.deepEqual(panels.map((panel) => [panel.getAttribute('role'), panel.tabIndex]), [
    ['tabpanel', 0],
    ['tabpanel', 0],
    ['tabpanel', 0],
    ['tabpanel', 0],
  ]);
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
  press('Home');
  assert.equal(document.activeElement, first);
  assert.equal(kept, 5, 'the page does not scroll');
  for (const held of ['altKey', 'ctrlKey', 'metaKey', 'shiftKey']) {
    press('ArrowLeft', { [held]: true });
  }
  press('x');
  assert.equal(document.activeElement, first, 'Alt and an arrow go back in the app');
  assert.equal(kept, 5);
  assert.equal(countCalls(calls, 'history'), 0);
  last.click();
  assert.equal(last.getAttribute('aria-selected'), 'true');
  assert.deepEqual([first.tabIndex, last.tabIndex], [-1, 0]);
  assert.equal(countCalls(calls, 'history'), 1);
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
  const { root } = await openTab('files', { entries: [entry], answers });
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
  const { root, text } = await openTab('requirements', {
    entries: [
      { ...ENTRY, bucket: 'other', id: 'gone', name: 'Another bucket' },
      { ...ENTRY, id: 'base', name: 'Base Library' },
      { ...ENTRY, id: 'extra', name: 'Extra' },
      entry,
    ],
    packages: [
      { ...PACKAGE, archive_blake3: 'new', catalog: { bucket: 'main', mod_id: 'base' } },
      { ...PACKAGE, version: '7.0', catalog: { bucket: 'other', mod_id: 'extra' } },
    ],
  });
  assert.equal(text('tab-requirements'), 'Requirements (3)');
  assert.equal(text('requirements-note'), 'Install also installs the required mods.');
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

test('a required mod in another version says that it needs an update', async () => {
  const { root, text } = await openTab('requirements', {
    entries: [
      { ...ENTRY, id: 'base', name: 'Base Library' },
      { ...ENTRY, dependencies: ['base'], dependency_versions: { base: '>=2.0.0' } },
    ],
    packages: [{ ...PACKAGE, catalog: { bucket: 'main', mod_id: 'base' } }],
  });
  const [row] = findAllByClass(root, 'modn-details__requirements')[0].children;
  assert.equal(row.children[1].textContent, 'Installed 1.0.0, 2.0.0 needed');
  assert.match(text('requirements-note'), /^Update the required mods first\./);
});

test('an installed mod from a source without a published hash needs no update', async () => {
  const { blake3, ...release } = ENTRY;
  assert.equal(blake3, 'new');
  const { root } = await openTab('requirements', {
    entries: [
      { ...release, id: 'base', name: 'Base Library' },
      { ...ENTRY, dependencies: ['base'] },
    ],
    packages: [{ ...PACKAGE, catalog: { bucket: 'main', mod_id: 'base' } }],
  });
  const [row] = findAllByClass(root, 'modn-details__requirements')[0].children;
  assert.equal(row.children[1].textContent, 'Installed 1.0.0');
});

test('a mod without requirements says so', async () => {
  const { text } = await openTab('requirements', { entries: [{ ...ENTRY, dependencies: [] }] });
  assert.equal(text('requirements-note'), 'This mod needs no other mod.');
  assert.equal(text('tab-requirements'), 'Requirements');
});

test('the history loads once and keeps its tab after an undo', async () => {
  const undo = deferred();
  const { root, calls } = await openTab('history', {
    entries: [ENTRY],
    packages: [PACKAGE],
    answers: {
      history: [
        { id: 'op-1', kind: 'install', installation: 'C:/game', packages: [{ mod_id: 'alpha' }] },
      ],
      undo: () => undo.promise,
    },
  });
  const button = findByTestId(root, 'history-undo');
  button.click();
  await flush();
  findByTestId(root, 'tab-files').click();
  findByTestId(root, 'tab-history').click();
  await flush();
  assert.equal(countCalls(calls, 'history'), 1);
  assert.equal(findByTestId(root, 'history-undo'), button, 'the running row stays');
  undo.resolve({ operation_id: 'op-2' });
  await flush(60);
  assert.equal(countCalls(calls, 'history'), 2, 'the page loads again after the undo');
  assert.equal(findByTestId(root, 'tab-history').getAttribute('aria-selected'), 'true');
  assert.equal(findByTestId(root, 'details-history').hidden, false);
});

test('a profile switch in the history says what it is and offers no undo', async () => {
  const entry = (id, kind) => ({
    id,
    kind,
    installation: 'C:/game',
    packages: [{ mod_id: 'alpha' }],
  });
  const { root } = await openTab('history', {
    entries: [ENTRY],
    packages: [PACKAGE],
    answers: { history: [entry('op-2', 'profile_switch'), entry('op-1', 'install')] },
  });
  const rows = findAllByClass(root, 'modn-history__entry');
  assert.deepEqual(
    rows.map((row) => [row.textContent, findByTestId(row, 'history-undo') !== null]),
    [['Switched the profile', false], ['InstalledUndo', true]],
  );
});

test('a page that cannot load keeps the history and claims nothing else', async () => {
  const { root, text } = await openTab('history', {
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
