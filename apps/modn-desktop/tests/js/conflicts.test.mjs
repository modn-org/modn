import assert from 'node:assert/strict';
import test from 'node:test';

import { showPage } from '../../ui/js/library.js';
import { pairsOf, talliesOf } from '../../ui/js/library/conflicts.js';
import { deferred, findAllByClass, findByTestId, flush, lastToast } from './support/fake-dom.mjs';
import { GAME, mountGame } from './support/game-view.mjs';
import { ENTRY, openTab, PACKAGE, texts } from './support/mod-page.mjs';

const MODS = ['Alpha', 'Beta', 'Gamma'].map((name) => ({
  id: name.toLowerCase(),
  bucket: 'main',
  name,
  version: '1.0',
}));
const PACKAGES = MODS.map(({ id }) => ({
  id: `p-${id}`,
  version: '1.0',
  catalog: { bucket: 'main', mod_id: id },
  enabled: true,
}));

const conflict = (path, packages, winner = packages[0]) => ({
  root: 'game',
  path,
  winner,
  consistent: winner === packages[0],
  claims: packages.map((id) => ({ package: id })),
});
const TWO = [conflict('Mods/a.lua', ['p-alpha', 'p-beta']), conflict('Mods/b.lua', ['p-alpha', 'p-beta'])];
const THREE = [
  conflict('Mods/a.lua', ['p-alpha', 'p-beta', 'p-gamma']),
  conflict('Mods/b.lua', ['p-beta', 'p-gamma']),
];
const WRONG = [
  conflict('Mods/a.lua', ['p-alpha', 'p-beta'], 'p-beta'),
  conflict('Mods/b.lua', ['p-alpha', 'p-beta'], null),
  conflict('Mods/c.lua', ['p-alpha', 'p-beta']),
];

async function open(conflicts, { page = 'profiles', order = ['p-alpha', 'p-beta', 'p-gamma'], ...answers } = {}) {
  const view = await mountGame({
    page,
    mods: MODS,
    packages: PACKAGES,
    answers: {
      list_profiles: {
        profiles: [
          {
            name: 'default',
            active: true,
            packages: order.map((id, index) => ({ package: id, rank: index + 1, enabled: true })),
          },
        ],
      },
      list_conflicts: typeof conflicts === 'function' ? conflicts : { conflicts },
      ...answers,
    },
  });
  await flush();
  const find = (id) => findByTestId(view.root, id);
  const texted = (name) => findAllByClass(view.root, name).map((node) => node.textContent);
  return {
    ...view,
    find,
    text: () => find('conflicts-status').textContent,
    pairs: () => texted('modn-conflicts__summary'),
    tallies: () => texted('modn-priority__tally'),
    rows: () => findAllByClass(find('conflicts'), 'modn-files__row').map(texts),
    sent: (command) => view.calls.filter((call) => call.command === command).map(({ args }) => args),
  };
}

async function repair(view) {
  view.find('conflicts-repair').click();
  await flush();
}

test('the winner of a file has one pair with each mod that loses it', () => {
  const pairs = pairsOf(THREE).map(({ winner, loser, files }) => [winner, loser, files.map((file) => file.path)]);
  assert.deepEqual(pairs, [
    ['p-alpha', 'p-beta', ['Mods/a.lua']],
    ['p-alpha', 'p-gamma', ['Mods/a.lua']],
    ['p-beta', 'p-gamma', ['Mods/b.lua']],
  ]);
  assert.deepEqual([...talliesOf(THREE)], [
    ['p-alpha', 'Wins 1 file'],
    ['p-beta', 'Wins 1 file · Loses 1 file'],
    ['p-gamma', 'Loses 2 files'],
  ]);
});

test('a profile without a shared file says so', async () => {
  const view = await open([]);
  assert.equal(view.text(), 'No two enabled mods of this profile write the same file.');
  const intro = findAllByClass(view.find('conflicts'), 'modn-muted')[0];
  assert.match(intro.textContent, /^These mods write/);
  assert.equal(intro.hidden, true);
  assert.deepEqual(view.pairs(), []);
  assert.deepEqual(view.tallies(), ['', '', '']);
  assert.equal(view.find('conflicts-broken').hidden, true);

  const one = await open([], { order: ['p-alpha'] });
  assert.equal(one.find('conflicts').hidden, true, 'one mod has no conflict');
  assert.deepEqual(one.sent('list_conflicts'), []);
});

test('two mods show one pair with its files and a mark in the priority list', async () => {
  const view = await open(TWO);
  assert.equal(view.text(), '2 files are in more than one mod.');
  assert.deepEqual(view.pairs(), ['Alpha wins over Beta · 2 files']);
  assert.deepEqual(view.rows(), [['Mods/a.lua'], ['Mods/b.lua']]);
  assert.deepEqual(view.tallies(), ['Wins 2 files', 'Loses 2 files', '']);
  assert.equal(view.find('conflicts-broken').hidden, true);
});

test('three mods on one file show each pair of the winner', async () => {
  const view = await open(THREE);
  assert.deepEqual(view.pairs(), [
    'Alpha wins over Beta · 1 file',
    'Alpha wins over Gamma · 1 file',
    'Beta wins over Gamma · 1 file',
  ]);
  assert.deepEqual(view.tallies(), ['Wins 1 file', 'Wins 1 file · Loses 1 file', 'Loses 2 files']);
});

test('Repair writes the files of the mods that win them', async () => {
  let current = WRONG;
  const view = await open(() => ({ conflicts: current }), {
    apply_profile: () => {
      current = [conflict('Mods/a.lua', ['p-alpha', 'p-beta'])];
      return {};
    },
  });
  assert.equal(
    view.find('conflicts-broken').children[0].textContent,
    '2 files in the game are not from the mod that wins them.',
  );
  assert.deepEqual(view.rows(), [
    ['Mods/a.lua', 'The game has the file of Beta'],
    ['Mods/b.lua', 'Not in the game'],
    ['Mods/c.lua'],
  ]);
  await repair(view);
  await flush();
  assert.deepEqual(view.sent('apply_profile').map(({ name }) => name), ['default']);
  assert.match(lastToast().textContent, /Files repaired/);
  assert.equal(document.activeElement.textContent, 'File conflicts');
  assert.equal(view.find('conflicts-broken').hidden, true);
  assert.deepEqual(view.rows(), [['Mods/a.lua']]);
  assert.equal(view.text(), '1 file is in more than one mod.');
});

test('a refused Repair says why and can run again', async () => {
  const running = deferred();
  const view = await open(WRONG, { apply_profile: () => running.promise });
  view.find('conflicts-repair').focus();
  await repair(view);
  assert.equal(view.find('conflicts-repair').disabled, true);
  view.find('conflicts-repair').blur();
  running.reject({ code: 'PROFILE_DRIFT' });
  await flush();
  assert.match(view.text(), /not the one that Modn expects\. Put the file of the mod back,/);
  assert.equal(document.activeElement, view.find('conflicts-repair'));
  assert.equal(view.find('conflicts-repair').disabled, false);
  assert.equal(view.find('conflicts-broken').hidden, false);
  assert.equal(lastToast(), null);
});

test('Apply order waits for a Repair', async () => {
  const running = deferred();
  const view = await open(WRONG, {
    apply_profile: () => running.promise,
    plan_profile_order: { changes: [] },
  });
  const apply = view.find('priority-apply');
  view.find('priority-down').click();
  await flush();
  assert.equal(apply.disabled, false);
  await repair(view);
  assert.equal(apply.disabled, true);
  running.reject({ code: 'PROFILE_DRIFT' });
  await flush();
  assert.equal(apply.disabled, false);
  assert.equal(view.sent('plan_profile_order').length, 2);
});

test('an interrupted operation shows Recover', async () => {
  const view = await open(WRONG, {
    apply_profile: () => {
      throw { code: 'PENDING_TRANSACTION' };
    },
  });
  await repair(view);
  assert.equal(view.find('library-recover').disabled, false);
});

test('a page that opens again reads the order and keeps an equal list', async () => {
  const profile = (packages) => ({
    profiles: [
      {
        name: 'default',
        active: true,
        packages: packages.map((id, index) => ({ package: id, rank: index + 1, enabled: true })),
      },
    ],
  });
  let order = ['p-alpha', 'p-beta'];
  let current = TWO;
  const view = await open(() => ({ conflicts: current }), { list_profiles: () => profile(order) });
  const visit = async () => {
    for (const page of ['home', 'profiles']) {
      showPage({ ...GAME, page });
      await flush();
    }
  };
  const names = () => findAllByClass(view.root, 'modn-priority__name').map((node) => node.textContent);
  const [pair] = findAllByClass(view.root, 'modn-conflicts__pair');
  await visit();
  assert.equal(findAllByClass(view.root, 'modn-conflicts__pair')[0], pair, 'an open pair stays open');

  order = ['p-beta', 'p-alpha'];
  current = [conflict('Mods/a.lua', order)];
  await visit();
  assert.deepEqual(names(), ['Beta', 'Alpha']);
  assert.deepEqual(view.pairs(), ['Beta wins over Alpha · 1 file']);
});

test('a read from before a Repair does not replace its message', async () => {
  let slow = null;
  const running = deferred();
  const view = await open(() => slow?.promise ?? { conflicts: WRONG }, {
    apply_profile: () => running.promise,
  });
  slow = deferred();
  for (const page of ['home', 'profiles']) {
    showPage({ ...GAME, page });
    await flush();
  }
  await repair(view);
  slow.resolve({ conflicts: [] });
  await flush();
  assert.equal(view.text(), 'Repairing the files…');
  assert.equal(view.pairs().length, 1);
});

test('a failed read from before a Repair or from before the user left says nothing', async () => {
  const running = deferred();
  const repairing = await open(WRONG, { apply_profile: () => running.promise });
  const visit = async (view) => {
    const slow = deferred();
    view.replies.list_conflicts = () => slow.promise;
    for (const page of ['home', 'profiles']) {
      showPage({ ...GAME, page });
      await flush();
    }
    return slow;
  };
  const late = await visit(repairing);
  await repair(repairing);
  late.reject({ code: 'STATE_ERROR' });
  await flush();
  assert.equal(repairing.text(), 'Repairing the files…');
  assert.equal(repairing.pairs().length, 1);

  const left = await open(WRONG);
  const before = left.text();
  const last = await visit(left);
  left.controller.abort();
  last.reject({ code: 'STATE_ERROR' });
  await flush();
  assert.equal(left.text(), before);
});

test('answers after the user left the game change nothing', async () => {
  const read = deferred();
  const loading = await open(() => read.promise);
  loading.controller.abort();
  read.resolve({ conflicts: TWO });
  await flush();
  assert.equal(loading.text(), 'Reading the shared files…');
  assert.deepEqual(loading.tallies(), ['', '', '']);

  const running = deferred();
  const repairing = await open(WRONG, { apply_profile: () => running.promise });
  await repair(repairing);
  const before = repairing.sent('list_profiles').length;
  repairing.controller.abort();
  running.resolve({});
  await flush();
  assert.match(lastToast().textContent, /Files repaired/);
  assert.equal(repairing.sent('list_profiles').length, before);
  assert.notEqual(document.activeElement.textContent, 'File conflicts');

  const failing = deferred();
  const refused = await open(WRONG, { apply_profile: () => failing.promise });
  await repair(refused);
  refused.controller.abort();
  failing.reject({ code: 'PROFILE_DRIFT' });
  await flush();
  assert.equal(refused.text(), 'Repairing the files…');
});

test('an interrupted operation that stops the read shows Recover', async () => {
  const view = await open(() => {
    throw { code: 'PENDING_TRANSACTION' };
  });
  assert.equal(view.find('library-recover').disabled, false);
});

test('a failed read removes the marks of the read before it', async () => {
  let fails = false;
  const view = await open(() => {
    if (fails) throw { code: 'STATE_ERROR' };
    return { conflicts: WRONG };
  });
  fails = true;
  for (const page of ['home', 'profiles']) {
    showPage({ ...GAME, page });
    await flush();
  }
  assert.match(view.text(), /^The shared files did not load\. /);
  assert.deepEqual(view.pairs(), []);
  assert.deepEqual(view.tallies(), ['', '', '']);
  assert.equal(view.find('conflicts-broken').hidden, true);
});

test('only the Profiles page reads the conflicts, and the last read counts', async () => {
  const reads = [];
  const view = await open(
    () => {
      reads.push(deferred());
      return reads.at(-1).promise;
    },
    { page: 'home' },
  );
  assert.equal(reads.length, 0);
  for (const page of ['profiles', 'home', 'profiles']) {
    showPage({ ...GAME, page });
    await flush();
  }
  assert.equal(view.text(), 'Reading the shared files…');
  reads[1].resolve({ conflicts: TWO });
  await flush();
  reads[0].resolve({ conflicts: [] });
  await flush();
  assert.equal(view.text(), '2 files are in more than one mod.');
});

const mine = [
  conflict('Mods/a.lua', ['pkg-1', 'p-beta']),
  conflict('Mods/b.lua', ['p-gamma', 'pkg-1', 'p-beta'], 'p-beta'),
  conflict('Mods/c.lua', ['p-gamma', 'p-beta']),
];

async function filesOf(options) {
  const view = await openTab('files', { entries: [ENTRY], packages: [PACKAGE], ...options });
  await flush();
  const section = findByTestId(view.root, 'shared-files');
  const pairs = () =>
    findAllByClass(section, 'modn-conflicts__summary').map((node) => node.textContent);
  return { ...view, section, pairs };
}

test('the page of a mod shows only the files that this mod shares', async () => {
  const item = (id, name) => ({ mod_id: id, name, package: { id: `p-${id}` } });
  const { section, pairs } = await filesOf({
    answers: {
      list_conflicts: { conflicts: mine },
      browse: { items: [item('beta', 'Beta Kit')], total: 1, page: 1, pages: 1 },
    },
  });
  assert.equal(section.hidden, false);
  assert.deepEqual(pairs(), ['Wins over Beta Kit · 1 file', 'Loses to p-gamma · 1 file']);
  assert.deepEqual(findAllByClass(section, 'modn-files__row').map(texts), [
    ['Mods/a.lua'],
    ['Mods/b.lua', 'The game has the file of Beta Kit'],
  ]);
  assert.match(section.children.at(-1).href, /\/profiles\?path=/);
});

test('a mod that shares no file has no section', async () => {
  const alone = await filesOf({ answers: { list_conflicts: { conflicts: [mine[2]] } } });
  assert.equal(alone.section.hidden, true);
  const fresh = await filesOf({ packages: [], answers: { list_conflicts: { conflicts: mine } } });
  assert.equal(fresh.section.hidden, true);
  assert.equal(fresh.calls.some(({ command }) => command === 'list_conflicts'), false);
});

test('the last read of the page counts', async () => {
  const reads = [];
  const { root, section, pairs } = await filesOf({
    answers: {
      list_conflicts: () => {
        reads.push(deferred());
        return reads.at(-1).promise;
      },
    },
  });
  for (const tab of ['description', 'files']) {
    findByTestId(root, `tab-${tab}`).click();
  }
  reads[1].resolve({ conflicts: mine });
  await flush();
  reads[0].resolve({ conflicts: [] });
  await flush();
  assert.equal(section.hidden, false);
  assert.equal(pairs().length, 2);
});

test('the page of a mod says when the shared files did not load', async () => {
  const { section } = await filesOf({
    answers: {
      list_conflicts: () => {
        throw { code: 'STATE_ERROR' };
      },
    },
  });
  assert.equal(section.hidden, false);
  assert.match(section.children[1].textContent, /^The shared files did not load\. /);
});
