import assert from 'node:assert/strict';
import test from 'node:test';

import { createBrowseControls } from '../../ui/js/library/browse.js';
import {
  mergeLibrary,
  tagsOf,
  updatable,
  viewModels,
  visibleModels,
} from '../../ui/js/library/data.js';
import { createUpdateAll } from '../../ui/js/library/update-all.js';
import { flush, installDom, installWindow } from './support/fake-dom.mjs';

const ENTRIES = [
  { id: 'alpha', bucket: 'main', name: 'Alpha', version: '2.0', tags: ['ui', 'qol'], authors: ['Ann'] },
  { id: 'beta', bucket: 'main', name: 'Beta', version: '1.0', tags: ['qol'] },
  { id: 'gamma', bucket: 'main', name: 'Gamma', version: '3.0' },
];
const PACKAGES = [
  { id: 'pkg-a', version: '1.0', catalog: { bucket: 'main', game_id: 'g', mod_id: 'alpha' } },
  {
    id: 'pkg-g',
    version: '2.0',
    pinned: true,
    catalog: { bucket: 'main', game_id: 'g', mod_id: 'gamma' },
  },
];

test('tags, search by mod ID and the tag filter', () => {
  const models = mergeLibrary(ENTRIES, PACKAGES);
  assert.deepEqual(tagsOf(models), ['qol', 'ui']);
  assert.deepEqual(models[0].authors, ['Ann']);
  const names = (list) => list.map((model) => model.modId);
  assert.deepEqual(names(visibleModels(models, 'all', '', 'qol')), ['alpha', 'beta']);
  assert.deepEqual(names(visibleModels(models, 'all', 'bet')), ['beta']);
  assert.deepEqual(names(visibleModels(models, 'all', 'gamm')), ['gamma']);
});

test('the Featured view keeps the featured mods in collection order', () => {
  const models = mergeLibrary(ENTRIES, PACKAGES);
  const featured = viewModels(models, 'featured', ['gamma', 'alpha', 'absent']);
  assert.deepEqual(
    featured.map((model) => model.modId),
    ['gamma', 'alpha'],
  );
  assert.equal(viewModels(models, 'name', ['gamma']).length, 3);
});

test('Update all leaves pinned and current packages out', () => {
  const models = mergeLibrary(ENTRIES, PACKAGES);
  assert.deepEqual(
    updatable(models).map((model) => model.modId),
    ['alpha'],
    'gamma has an update but is pinned',
  );
});

test('the Featured view is offered only with a featured collection', () => {
  installDom();
  const controls = createBrowseControls(() => {});
  const view = controls.element.children[0].children[1];
  assert.deepEqual(
    view.children.map((option) => option.value),
    ['name'],
  );
  controls.setFeatured(['alpha']);
  assert.deepEqual(
    view.children.map((option) => option.value),
    ['featured', 'name'],
  );
});

test('losing the featured collection falls back to Name and re-renders', () => {
  installDom();
  let changes = 0;
  const controls = createBrowseControls(() => {
    changes += 1;
  });
  const view = controls.element.children[0].children[1];
  controls.setFeatured(['alpha']);
  view.value = 'featured';
  for (const listener of view.listeners.get('change') || []) {
    listener();
  }
  assert.equal(controls.state.view, 'featured');
  assert.equal(changes, 1, 'the user pick re-renders once');

  controls.setFeatured([]);
  assert.equal(controls.state.view, 'name', 'the view falls back to Name');
  assert.deepEqual(
    view.children.map((option) => option.value),
    ['name'],
    'the picker no longer offers Featured',
  );
  assert.equal(changes, 2, 'the fallback re-renders the grid');
});

test('Update all updates each package in turn and stops at a refusal', async () => {
  installDom();
  const calls = [];
  installWindow({
    invoke: async (command, args) => {
      calls.push({ command, args });
      if (command === 'update' && args.packageId === 'pkg-b') {
        throw { code: 'NATIVE_INJECTOR_NOT_ALLOWED', message: 'native' };
      }
      return {};
    },
  });
  const packages = [
    ...PACKAGES,
    { id: 'pkg-b', version: '0.5', catalog: { bucket: 'main', game_id: 'g', mod_id: 'beta' } },
  ];
  const status = document.createElement('p');
  let settled = 0;
  const control = createUpdateAll({
    ctx: { gameId: 'g', path: 'C:/game' },
    models: () => mergeLibrary(ENTRIES, packages),
    status,
    onSettled: async () => {
      settled += 1;
    },
  });
  assert.equal(control.element.disabled, false);
  control.element.click();
  await flush();
  await flush();
  const updates = calls.filter((call) => call.command === 'update');
  assert.deepEqual(
    updates.map((call) => call.args.packageId),
    ['pkg-a', 'pkg-b'],
  );
  assert.equal(settled, 1);
  assert.match(status.textContent, /^Beta: /);
});
