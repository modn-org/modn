import assert from 'node:assert/strict';
import test from 'node:test';

import { showPage } from '../../ui/js/library.js';
import { createUpdateAll } from '../../ui/js/library/update-all.js';
import { lastPageHref } from '../../ui/js/library/pages.js';
import { parseRoute } from '../../ui/js/route.js';
import {
  deferred,
  findAllByClass,
  findByTestId,
  fire,
  flush,
  installDom,
  installWindow,
  ROW_HEIGHT,
} from './support/fake-dom.mjs';
import { browseAnswer } from './support/browse-answer.mjs';
import { GAME, mountGame } from './support/game-view.mjs';

const NO_FILTERS = { text: '', tags: [], state: null, page: 1, pageSize: 30 };

const MODS = [
  { id: 'alpha', bucket: 'main', name: 'Alpha', version: '2.0', tags: ['ui', 'qol'], released_on: '2026-05-01' },
  { id: 'beta', bucket: 'main', name: 'Beta', version: '1.0', tags: ['qol'] },
  { id: 'gamma', bucket: 'main', name: 'Gamma', version: '1.0' },
];
const OLD_PACKAGES = [
  { id: 'pkg-a', version: '1.0', catalog: { mod_id: 'alpha' } },
  { id: 'pkg-b', version: '0.9', catalog: { mod_id: 'beta' } },
];
const MANY = Array.from({ length: 65 }, (_, index) => ({
  id: `mod-${index}`,
  bucket: 'main',
  name: `Mod ${String(index + 1).padStart(2, '0')}`,
  version: '1.0',
  tags: ['bulk'],
}));

function names(root) {
  return findAllByClass(root, 'modn-tile__name').map((node) => node.textContent);
}

function tick(root, tag, checked = true) {
  const box = findByTestId(root, `tag-${tag}`);
  box.focus();
  box.checked = checked;
  fire(box, 'change');
}

function type(root, text) {
  const search = findByTestId(root, 'library-search');
  search.value = text;
  fire(search, 'input');
}

function runTimers(timers) {
  const waiting = [...timers.values()];
  timers.clear();
  for (const callback of waiting) {
    callback();
  }
}

test('several tags keep only the mods that have them all, and show how many remain', async () => {
  const themed = { id: 'delta', bucket: 'main', name: 'Delta', version: '1.0', tags: ['ui'] };
  const { root } = await mountGame({ page: 'browse', mods: [...MODS, themed] });
  assert.equal(findByTestId(root, 'library-count').textContent, 'Showing 1–4 of 4 mods');
  tick(root, 'qol');
  await flush();
  assert.deepEqual(names(root), ['Alpha', 'Beta']);
  tick(root, 'ui');
  await flush();
  assert.deepEqual(names(root), ['Alpha']);
  assert.equal(findByTestId(root, 'library-count').textContent, 'Showing 1–1 of 1 mod');
  tick(root, 'qol', false);
  await flush();
  assert.deepEqual(names(root), ['Alpha', 'Delta']);
  assert.equal(findByTestId(root, 'tag-ui').checked, true);
  assert.equal(findByTestId(root, 'tag-qol').checked, false);
});

test('a tag keeps the keyboard focus after its list renders again', async () => {
  const { root } = await mountGame({ page: 'browse', mods: MANY });
  window.location.hash = '#/game/demo/browse?path=C%3A%2Fgame&page=2';
  await flush();
  tick(root, 'bulk');
  await flush();
  assert.equal(parseRoute(window.location.hash).filters.page, 1);
  assert.equal(document.activeElement, findByTestId(root, 'tag-bulk'));
  assert.equal(document.focusScrolled, false, 'the page does not scroll to the tag');
});

test('the tag list keeps its place when other tags leave it', async () => {
  const mods = [
    { id: 'first', bucket: 'main', name: 'First', version: '1.0', tags: ['a', 'b', 'c'] },
    { id: 'second', bucket: 'main', name: 'Second', version: '1.0', tags: ['c', 'd', 'e'] },
  ];
  const { root } = await mountGame({ page: 'browse', mods });
  const [list] = findAllByClass(root, 'modn-library__tag-list');
  const place = (tag) =>
    list.children.findIndex((item) => item.contains(findByTestId(root, tag))) * ROW_HEIGHT -
    list.scrollTop;
  list.scrollTop = 3 * ROW_HEIGHT;
  findByTestId(root, 'tag-d').focus();
  tick(root, 'd');
  await flush();
  assert.equal(list.children.length, 3);
  assert.equal(place('tag-d'), 0, 'the chosen tag does not move');

  document.activeElement.blur();
  list.scrollTop = ROW_HEIGHT;
  window.location.hash = '#/game/demo/browse?path=C%3A%2Fgame';
  await flush();
  assert.equal(list.children.length, 5);
  assert.equal(list.scrollTop, ROW_HEIGHT, 'the list does not jump to its start');
});

test('an empty result says so and keeps the chosen tag', async () => {
  const { root } = await mountGame({ page: 'browse', mods: MODS });
  tick(root, 'ui');
  await flush();
  window.location.hash = '#/game/demo/browse?path=C%3A%2Fgame&q=gamma&tag=ui';
  await flush();
  assert.deepEqual(names(root), []);
  assert.match(findByTestId(root, 'library-empty').textContent, /No mods match your search/);
  assert.equal(findByTestId(root, 'library-count').textContent, 'No mods');
  assert.equal(findByTestId(root, 'tag-ui').checked, true, 'the tag can still be cleared');
  assert.equal(findByTestId(root, 'library-pager').hidden, true);
});

test('the pager links to its neighbours, and the last page has no next page', async () => {
  const { root } = await mountGame({ page: 'browse', mods: MANY });
  assert.equal(names(root).length, 30);
  assert.equal(findByTestId(root, 'pager-previous'), null);
  window.location.hash = findByTestId(root, 'pager-next').href;
  await flush();
  assert.equal(names(root)[0], 'Mod 31');
  assert.equal(document.activeElement, findByTestId(root, 'page-title'));
  window.location.hash = findByTestId(root, 'pager-next').href;
  await flush();
  assert.equal(names(root).length, 5);
  assert.equal(findByTestId(root, 'library-count').textContent, 'Showing 61–65 of 65 mods');
  assert.equal(findByTestId(root, 'pager-next'), null);
  assert.ok(findByTestId(root, 'pager-previous'));
});

test('Back shows the earlier filters and results without a new request', async () => {
  const { root, visited, asked } = await mountGame({ page: 'browse', mods: MODS });
  window.location.hash = '#/game/demo/browse?path=C%3A%2Fgame';
  await flush();
  tick(root, 'ui');
  await flush();
  findByTestId(root, 'filter-available').click();
  await flush();
  assert.equal(asked().length, 3);
  window.location.hash = visited[0];
  assert.deepEqual(names(root), ['Alpha', 'Beta', 'Gamma']);
  assert.equal(findByTestId(root, 'tag-ui').checked, false);
  assert.equal(findByTestId(root, 'filter-all').getAttribute('aria-selected'), 'true');
  assert.equal(asked().length, 3);
});

test('a search waits for a pause in typing and leaves one history entry', async () => {
  const { root, timers, visited, asked } = await mountGame({ page: 'browse', mods: MODS });
  window.location.hash = '#/game/demo/browse?path=C%3A%2Fgame';
  await flush();
  const before = asked().length;
  for (const text of ['b', 'be', 'bet']) {
    type(root, text);
  }
  await flush();
  assert.equal(asked().length, before, 'no request while the user types');
  runTimers(timers);
  await flush();
  assert.deepEqual(asked().slice(before).map((filters) => filters.text), ['bet']);
  assert.deepEqual(names(root), ['Beta']);
  assert.equal(visited.length, 1);
  assert.equal(parseRoute(visited[0]).filters.text, 'bet');
});

test('an answer that arrives while the user types keeps the text', async () => {
  const answers = [deferred(), deferred()];
  let asked = 0;
  const { root, timers } = await mountGame({
    page: 'browse',
    answers: {
      browse: ({ filters }) =>
        filters.text ? answers[asked++].promise : browseAnswer(MODS, [], filters),
    },
  });
  type(root, 'be');
  runTimers(timers);
  await flush();
  type(root, 'bet');
  answers[0].resolve(browseAnswer(MODS, [], { ...NO_FILTERS, text: 'be' }));
  await flush();
  assert.equal(findByTestId(root, 'library-search').value, 'bet');
  runTimers(timers);
  await flush();
  assert.equal(parseRoute(window.location.hash).filters.text, 'bet');
});

test('a tag chosen before the pause ends keeps the typed text', async () => {
  const { root, timers, asked } = await mountGame({ page: 'browse', mods: MODS });
  type(root, 'alp');
  tick(root, 'qol');
  await flush();
  assert.equal(findByTestId(root, 'library-search').value, 'alp');
  assert.deepEqual(names(root), ['Alpha']);
  assert.deepEqual(asked().at(-1).tags, ['qol']);
  const before = asked().length;
  runTimers(timers);
  await flush();
  assert.equal(asked().length, before, 'the search does not run again');
});

test('a new route ends a search that waits', async () => {
  const { root, timers } = await mountGame({ page: 'browse', mods: MANY });
  type(root, 'mod 6');
  window.location.hash = '#/game/demo/browse?path=C%3A%2Fgame&page=2';
  await flush();
  runTimers(timers);
  await flush();
  assert.equal(findByTestId(root, 'library-search').value, '');
  assert.equal(parseRoute(window.location.hash).filters.page, 2);
  assert.equal(names(root)[0], 'Mod 31');
});

test('an answer from before a change is asked again', async () => {
  const early = deferred();
  const packages = [];
  let slow = true;
  const { root } = await mountGame({
    page: 'browse',
    answers: {
      browse: ({ filters }) => {
        const answer = browseAnswer(MODS, [...packages], filters);
        if (filters.tags.length > 0 && slow) {
          slow = false;
          return early.promise.then(() => answer);
        }
        return answer;
      },
      install_mod: () => {
        packages.push({ id: 'p1', version: '2.0', catalog: { mod_id: 'alpha' } });
        return {};
      },
    },
  });
  tick(root, 'ui');
  tick(root, 'ui', false);
  await flush();
  findAllByClass(findByTestId(root, 'mod-tile-alpha'), 'modn-op__button')[0].click();
  await flush();
  await flush();
  early.resolve();
  await flush();
  tick(root, 'ui');
  await flush();
  assert.equal(findByTestId(root, 'mod-tile-alpha').dataset.installed, 'true');
});

test('a list that does not load shows its filters and no old rows', async () => {
  const { root } = await mountGame({
    page: 'browse',
    answers: {
      browse: ({ filters }) => {
        if (filters.tags.length > 0) {
          throw { code: 'BACKEND_FAILED', message: 'failed' };
        }
        return browseAnswer(MODS, [], filters);
      },
    },
  });
  window.location.hash = '#/game/demo/browse?path=C%3A%2Fgame&tag=ui';
  await flush();
  assert.deepEqual(names(root), []);
  assert.equal(findByTestId(root, 'library-count').textContent, '');
  assert.equal(findByTestId(root, 'tag-ui').checked, true);
  assert.equal(findAllByClass(root, 'modn-status--error').length, 1);

  window.location.hash = '#/game/demo/browse?path=C%3A%2Fgame';
  await flush();
  assert.equal(names(root).length, MODS.length);
  assert.equal(findAllByClass(root, 'modn-status--error').length, 0);
  assert.equal(findAllByClass(root, 'modn-status')[0].textContent, '');

  window.location.hash = '#/game/demo/browse?path=C%3A%2Fgame&tag=qol';
  await flush();
  assert.equal(findAllByClass(root, 'modn-status--error').length, 1);
  window.location.hash = '#/game/demo/browse?path=C%3A%2Fgame&q=beta';
  await flush();
  assert.deepEqual(names(root), ['Beta']);
  assert.equal(findAllByClass(root, 'modn-status--error').length, 0);
});

test('a refresh that fails keeps the rows of the same filters', async () => {
  let fail = false;
  const { root } = await mountGame({
    page: 'browse',
    answers: {
      browse: ({ filters }) => {
        if (fail) {
          throw { code: 'BACKEND_FAILED', message: 'failed' };
        }
        return browseAnswer(MODS, [], filters);
      },
      install_mod: () => {
        fail = true;
        return {};
      },
    },
  });
  findAllByClass(findByTestId(root, 'mod-tile-alpha'), 'modn-op__button')[0].click();
  await flush();
  await flush();
  assert.equal(names(root).length, MODS.length);
  assert.equal(findAllByClass(root, 'modn-status--error').length, 1);
});

test('the progress of Update all stays while another page loads', async () => {
  const running = deferred();
  const old = { id: 'pkg-a', version: '1.0', catalog: { mod_id: 'alpha' } };
  const { root } = await mountGame({
    page: 'installed',
    mods: MODS,
    packages: [old],
    answers: { update: () => running.promise },
  });
  findByTestId(root, 'library-update-all').click();
  await flush();
  window.location.hash = '#/game/demo/browse?path=C%3A%2Fgame';
  await flush();
  assert.equal(findAllByClass(root, 'modn-status')[0].textContent, 'Updating 1 of 1: Alpha');
  running.resolve({});
  await flush();
  await flush();
  assert.equal(findAllByClass(root, 'modn-status')[0].textContent, '');
});

test('the progress of Update all is no error after a list fails to load', async () => {
  const running = [deferred(), deferred()];
  let updated = 0;
  const { root } = await mountGame({
    page: 'installed',
    answers: {
      browse: ({ filters }) => {
        if (filters.tags.length > 0) {
          throw { code: 'BACKEND_FAILED', message: 'failed' };
        }
        return browseAnswer(MODS, OLD_PACKAGES, filters);
      },
      update: () => running[updated++].promise,
    },
  });
  findByTestId(root, 'library-update-all').click();
  await flush();
  window.location.hash = '#/game/demo/browse?path=C%3A%2Fgame&tag=ui';
  await flush();
  assert.equal(findAllByClass(root, 'modn-status--error').length, 1);
  running[0].resolve({});
  await flush();
  const [status] = findAllByClass(root, 'modn-status');
  assert.match(status.textContent, /^Updating 2 of 2: /);
  assert.equal(status.classList.contains('modn-status--error'), false);
  running[1].resolve({});
  await flush();
});

test('a closed view drops a search that waits', async () => {
  const { root, timers, controller, asked } = await mountGame({ page: 'browse', mods: MODS });
  type(root, 'bet');
  controller.abort();
  runTimers(timers);
  await flush();
  assert.equal(asked().length, 1);
});

test('a slow answer never replaces the answer to a later filter', async () => {
  const slow = deferred();
  const late = { items: [{ name: 'Late', release: MODS[0] }], total: 1, page: 1, pages: 1 };
  const { root } = await mountGame({
    page: 'browse',
    answers: {
      browse: ({ filters }) => (filters.tags.includes('ui') ? slow.promise : late),
    },
  });
  window.location.hash = '#/game/demo/browse?path=C%3A%2Fgame&tag=ui';
  window.location.hash = '#/game/demo/browse?path=C%3A%2Fgame&tag=qol';
  await flush();
  slow.resolve({ items: [], total: 0, page: 1, pages: 1 });
  await flush();
  assert.deepEqual(names(root), ['Late']);
});

test('only the orders that the answer offers can be chosen', async () => {
  const { root, asked } = await mountGame({ page: 'browse', mods: MODS });
  const sort = findByTestId(root, 'library-sort');
  assert.deepEqual(
    sort.children.map((option) => option.textContent),
    ['Name', 'Last updated'],
  );
  sort.value = 'updated';
  fire(sort, 'change');
  await flush();
  assert.equal(asked().at(-1).sort, 'updated');
  assert.equal(parseRoute(window.location.hash).filters.sort, 'updated');
});

test('the mod page leads back to the list with its filters', async () => {
  await mountGame({ page: 'browse', mods: MODS });
  const href = '#/game/demo/browse?path=C%3A%2Fgame&q=al&tag=ui&page=2';
  window.location.hash = href;
  await flush();
  assert.equal(lastPageHref(GAME), href);
  assert.equal(
    lastPageHref({ gameId: 'other', path: 'D:/other' }),
    '#/game/other/browse?path=D%3A%2Fother',
  );
});

test('a route with unknown filter values shows the unfiltered list', () => {
  const { filters } = parseRoute(
    '#/game/demo/browse?tag=ui&tag=ui&tag=&state=gone&sort=random&page=-3',
  );
  assert.deepEqual(filters, { text: '', tags: ['ui'], state: '', sort: 'name', page: 1 });
});

test('Update all updates each package in turn and stops at a refusal', async () => {
  installDom();
  const updated = [];
  installWindow({
    invoke: async (command, args) => {
      if (command !== 'update') {
        return {};
      }
      updated.push(args.packageId);
      if (args.packageId === 'pkg-b') {
        throw { code: 'NATIVE_INJECTOR_NOT_ALLOWED', message: 'native' };
      }
      return {};
    },
  });
  const status = document.createElement('p');
  let settled = 0;
  const control = createUpdateAll({
    ctx: GAME,
    updates: () => [
      { packageId: 'pkg-a', name: 'Alpha' },
      { packageId: 'pkg-b', name: 'Beta' },
      { packageId: 'pkg-c', name: 'Gamma' },
    ],
    status,
    onSettled: async () => {
      settled += 1;
    },
  });
  assert.equal(control.element.disabled, false);
  control.element.click();
  await flush();
  await flush();
  assert.deepEqual(updated, ['pkg-a', 'pkg-b']);
  assert.equal(settled, 1);
  assert.match(status.textContent, /^Beta: /);
});
