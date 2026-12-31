import assert from 'node:assert/strict';
import test from 'node:test';

import { showPage } from '../../ui/js/library.js';
import { createHomeRows } from '../../ui/js/library/rows.js';
import { parseRoute } from '../../ui/js/route.js';
import { deferred, findAllByClass, findByTestId, fire, flush } from './support/fake-dom.mjs';
import { GAME, mountGame } from './support/game-view.mjs';

const MODS = [
  { id: 'alpha', bucket: 'main', name: 'Alpha', version: '2.0', authors: ['Ann'], dependencies: ['core'] },
  { id: 'beta', bucket: 'main', name: 'Beta', version: '1.0', released_on: '2026-03-01', dependencies: ['core'] },
  { id: 'core', bucket: 'main', name: 'Core', version: '1.0', released_on: '2026-04-01', featured: true },
];
const TITLES = { featured: 'Featured', updated: 'Recently updated', required: 'Most required by other mods' };

function row(root, sort) {
  return findByTestId(root, `row-${sort}`);
}

function names(section) {
  return findAllByClass(section, 'modn-row-card__name').map((node) => node.textContent);
}

function scrolled(section, scrollWidth) {
  const track = findAllByClass(section, 'modn-library__row-track')[0];
  const moves = [];
  Object.assign(track, { clientWidth: 400, scrollWidth, scrollLeft: 0 });
  track.children.forEach((card, index) => {
    Object.assign(card, { offsetWidth: 150, offsetLeft: 2 + index * 160 });
  });
  track.scrollBy = (move) => moves.push(move.left);
  fire(track, 'scrollend');
  return { track, moves };
}

test('Home shows each row with only the mods that have its data', async () => {
  const { root, asked } = await mountGame({ mods: MODS });
  await flush();
  assert.deepEqual(names(row(root, 'featured')), ['Core']);
  assert.deepEqual(names(row(root, 'updated')), ['Core', 'Beta']);
  assert.deepEqual(names(row(root, 'required')), ['Core']);
  for (const [sort, title] of Object.entries(TITLES)) {
    assert.equal(row(root, sort).hidden, false);
    assert.equal(row(root, sort).getAttribute('aria-label'), title);
    const { page, filters } = parseRoute(findByTestId(root, `row-${sort}-all`).href);
    assert.deepEqual([page, filters.sort], ['browse', sort]);
  }
  assert.equal(asked().length, 4);
  assert.deepEqual(
    asked()
      .slice(1)
      .map((filters) => filters.pageSize),
    [12, 12, 12],
  );
  const card = parseRoute(findByTestId(row(root, 'featured'), 'row-mod-core').href);
  assert.deepEqual([card.view, card.gameId, card.modId], ['details', 'demo', 'core']);
});

test('a catalog without dates, featured mods or dependencies shows no row', async () => {
  const { root, asked } = await mountGame({
    mods: [{ id: 'plain', bucket: 'main', name: 'Plain', version: '1.0' }],
  });
  await flush();
  for (const sort of Object.keys(TITLES)) {
    assert.equal(row(root, sort).hidden, true, sort);
  }
  assert.equal(asked().length, 1, 'an order without data is not asked for');
});

test('one row that fails leaves the other rows', async () => {
  const { root } = await mountGame({
    mods: MODS,
    answers: {
      browse: ({ filters }) => {
        if (filters.sort === 'updated') {
          throw { code: 'STATE_ERROR', message: 'busy' };
        }
        const release = MODS[2];
        const item = { name: 'Core', release, featured: true, required_by: 2 };
        return { items: [item], total: 1, sorts: ['name', 'featured', 'updated', 'required'] };
      },
    },
  });
  await flush();
  assert.equal(row(root, 'updated').hidden, true);
  assert.deepEqual(names(row(root, 'featured')), ['Core']);
});

test('a card says who made the mod, or its state when it is installed', async () => {
  const { root } = await mountGame({
    mods: MODS.map((mod) => ({ ...mod, featured: true })),
    packages: [{ id: 'p', version: '0.9', catalog: { bucket: 'main', mod_id: 'beta' } }],
  });
  await flush();
  const notes = findAllByClass(row(root, 'featured'), 'modn-row-card__note');
  assert.deepEqual(
    notes.map((node) => node.textContent),
    ['By Ann', 'Update available', ''],
  );
});

test('the arrows move a row by the cards that fit and stop at both ends', async () => {
  const { root } = await mountGame({ mods: MODS });
  await flush();
  const section = row(root, 'updated');
  const back = findByTestId(section, 'row-updated-back');
  const on = findByTestId(section, 'row-updated-on');
  scrolled(section, 400);
  assert.equal(on.hidden, true, 'a row that fits needs no arrows');

  const { track, moves } = scrolled(section, 1000);
  assert.deepEqual([back.hidden, back.disabled, on.disabled], [false, true, false]);
  on.focus();
  on.click();
  assert.deepEqual(moves, [320], 'the card that is cut off comes first in the next view');
  track.scrollLeft = 600;
  fire(track, 'scrollend');
  assert.deepEqual([back.disabled, on.disabled], [false, true]);
  assert.equal(document.activeElement, back, 'the focus leaves the arrow that turned off');
  back.click();
  assert.deepEqual(moves, [320, -320]);
  back.focus();
  track.scrollLeft = 0;
  fire(track, 'scrollend');
  assert.equal(document.activeElement, on, 'at the start the focus goes to the other arrow');
});

test('the arrows of a row narrower than one card move it by one card', async () => {
  const { root } = await mountGame({ mods: MODS });
  await flush();
  const { track, moves } = scrolled(row(root, 'updated'), 1000);
  track.clientWidth = 100;
  findByTestId(root, 'row-updated-on').click();
  assert.deepEqual(moves, [160]);
});

test('the arrows follow the width of the row until the view closes', async () => {
  const { root, controller } = await mountGame({ mods: MODS });
  await flush();
  const section = row(root, 'updated');
  const { track } = scrolled(section, 1000);
  const on = findByTestId(section, 'row-updated-on');
  track.clientWidth = 1000;
  ResizeObserver.active.get(track)();
  assert.equal(on.hidden, true);
  controller.abort();
  assert.equal(ResizeObserver.active.size, 0);
});

const rowModel = (modId) => ({
  bucket: 'main',
  modId,
  name: modId,
  authors: [],
  featured: true,
  hasImage: true,
  installedPackage: null,
});

test('a refresh keeps the focus on the card of the same mod', async () => {
  await mountGame();
  const answers = [['alpha', 'core'], ['core', 'alpha'], ['alpha']];
  const rows = createHomeRows(GAME, { first: async () => answers.shift().map(rowModel) });
  await rows.show(['featured']);
  findByTestId(rows.element, 'row-mod-core').focus();
  await rows.show(['featured']);
  assert.equal(document.activeElement, findByTestId(rows.element, 'row-mod-core'));
  assert.equal(document.focusScrolled, false);
  await rows.show(['featured']);
  assert.equal(document.activeElement, findByTestId(rows.element, 'row-featured-all'));
  rows.destroy();
});

test('the pictures of a row load for its cards and stop with the view', async () => {
  const { calls } = await mountGame({
    answers: { auto_images: { enabled: true }, load_thumbnails: () => new Promise(() => {}) },
  });
  const callbacks = [];
  const observed = [];
  globalThis.IntersectionObserver = class {
    constructor(callback) {
      callbacks.push(callback);
    }
    observe(target) {
      observed.push(target);
    }
    disconnect() {}
  };
  const rows = createHomeRows(GAME, { first: async () => [rowModel('core')] });
  await rows.show(['featured']);
  await flush();
  assert.deepEqual(observed, findAllByClass(rows.element, 'modn-row-card__art'));
  const visible = observed.map((target) => ({ target, isIntersecting: true }));
  callbacks.forEach((callback) => callback(visible));
  await flush();
  const commands = () => calls.map((call) => call.command);
  assert.ok(commands().includes('load_thumbnails'));
  rows.destroy();
  await flush();
  assert.ok(commands().includes('cancel_thumbnails'));
});

test('a return to Home keeps the cards', async () => {
  const { root } = await mountGame({ mods: MODS });
  await flush();
  const card = findByTestId(row(root, 'featured'), 'row-mod-core');
  showPage({ ...GAME, page: 'collections' });
  showPage({ ...GAME, page: 'home' });
  await flush();
  assert.equal(findByTestId(row(root, 'featured'), 'row-mod-core'), card);
});

test('an answer that comes after the view closed changes nothing', async () => {
  const late = deferred();
  const { root, controller } = await mountGame({
    mods: MODS,
    answers: {
      browse: ({ filters }) =>
        filters.sort === 'name' ? { sorts: ['name', 'featured'], total: 0 } : late.promise,
    },
  });
  controller.abort();
  late.resolve({ items: [{ name: 'Core', release: MODS[2], featured: true }], total: 1 });
  await flush();
  assert.deepEqual(names(row(root, 'featured')), []);
});
