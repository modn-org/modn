import assert from 'node:assert/strict';
import test from 'node:test';

import { showPage } from '../../ui/js/library.js';
import { pageFor, pageHref } from '../../ui/js/library/pages.js';
import { deferred, find, findAllByClass, findByTestId, fire, flush } from './support/fake-dom.mjs';
import { browseAnswer } from './support/browse-answer.mjs';
import { GAME, mountGame } from './support/game-view.mjs';

const PAGES = ['home', 'browse', 'installed', 'collections'];
const MODS = [
  { id: 'alpha', bucket: 'main', name: 'Alpha', version: '2.0' },
  { id: 'beta', bucket: 'main', name: 'Beta', version: '1.0' },
  { id: 'gamma', bucket: 'main', name: 'Gamma', version: '1.0' },
];
const PACKAGES = [
  { id: 'p-alpha', mod_id: 'alpha', version: '1.0', catalog: { bucket: 'main', mod_id: 'alpha' } },
];

function mount(options = {}) {
  return mountGame({ mods: MODS, packages: PACKAGES, ...options });
}

function tiles(root) {
  return findAllByClass(root, 'modn-tile__name').map((node) => node.textContent);
}

function currentLinks(root) {
  return findAllByClass(root, 'modn-library__nav-link')
    .filter((link) => link.getAttribute('aria-current') === 'page')
    .map((link) => link.textContent);
}

test('each page has a route and an unknown page has none', () => {
  assert.equal(pageFor(undefined), 'home');
  assert.equal(pageFor('browse'), 'browse');
  assert.equal(pageFor('installed'), 'installed');
  assert.equal(pageFor('collections'), 'collections');
  assert.equal(pageFor('home'), null);
  assert.equal(pageFor('mod'), null);
  assert.equal(pageHref(GAME, 'home'), '#/game/demo?path=C%3A%2Fgame');
  assert.equal(pageHref(GAME, 'installed'), '#/game/demo/installed?path=C%3A%2Fgame');
  assert.equal(pageHref({ gameId: 'demo', path: '' }, 'browse'), '#/game/demo/browse');
});

test('every page marks its own link and moves the focus to its heading', async () => {
  const { root } = await mount();
  assert.deepEqual(currentLinks(root), ['Home']);
  for (const [page, label] of [
    ['browse', 'Browse'],
    ['installed', 'Installed'],
    ['collections', 'Collections'],
    ['home', 'Home'],
  ]) {
    assert.equal(showPage({ ...GAME, page }), true);
    assert.deepEqual(currentLinks(root), [label]);
    assert.deepEqual(
      findAllByClass(root, 'modn-library__nav-link--current').map((link) => link.textContent),
      [label],
    );
    const heading = findByTestId(root, 'page-title');
    assert.equal(heading.textContent, label);
    assert.equal(document.activeElement, heading);
  }
});

test('Home counts the mods, and Installed holds the archive, pack and update actions', async () => {
  const { root } = await mount();
  assert.equal(findByTestId(root, 'summary-installed').textContent, '1 installed mod');
  assert.equal(findByTestId(root, 'summary-updates').textContent, '1 update');
  assert.equal(findByTestId(root, 'summary-available').textContent, '2 mods to install');
  const actions = ['library-install-archive', 'library-import-pack', 'library-update-all'];
  for (const page of PAGES) {
    showPage({ ...GAME, page });
    for (const action of actions) {
      assert.equal(Boolean(findByTestId(root, action)), page === 'installed', `${action} on ${page}`);
    }
  }
});

test('Browse lists every mod and Installed only the installed ones, whatever the filters', async () => {
  const { root } = await mount({ page: 'browse' });
  assert.deepEqual(tiles(root), ['Alpha', 'Beta', 'Gamma']);
  findByTestId(root, 'filter-available').click();
  await flush();
  const available = window.location.hash;
  assert.deepEqual(tiles(root), ['Beta', 'Gamma']);
  showPage({ ...GAME, page: 'installed' });
  await flush();
  assert.deepEqual(tiles(root), ['Alpha']);
  assert.equal(findAllByClass(root, 'modn-tabs')[0].hidden, true);
  window.location.hash = available;
  await flush();
  assert.deepEqual(tiles(root), ['Beta', 'Gamma'], 'the route of Browse holds its filter');
});

test('a search changes neither the counts nor Update all', async () => {
  const { root, timers } = await mount({ page: 'installed' });
  const search = findByTestId(root, 'library-search');
  search.value = 'beta';
  fire(search, 'input');
  [...timers.values()].at(-1)();
  await flush();
  assert.deepEqual(tiles(root), []);
  assert.equal(findByTestId(root, 'library-update-all').disabled, false);
  showPage({ ...GAME, page: 'home' });
  await flush();
  assert.equal(findByTestId(root, 'summary-updates').textContent, '1 update');
});

test('a running install survives a page change and keeps its toast', async () => {
  const finished = deferred();
  const { root, calls } = await mount({
    page: 'browse',
    answers: { install_mod: () => finished.promise },
  });
  find(root, (node) => node.getAttribute('aria-label') === 'Install Beta').click();
  await flush();
  assert.equal(calls.filter((call) => call.command === 'install_mod').length, 1);
  showPage({ ...GAME, page: 'collections' });
  finished.resolve({ operationId: 'op-1' });
  await flush();
  await flush();
  const toast = findByTestId(document.body, 'toast');
  assert.ok(toast, 'the install that ran on Browse reports on Collections');
  assert.match(toast.textContent, /Install done/);
});

test('a refusal that comes after a page change is not lost', async () => {
  const refused = deferred();
  const { root } = await mount({
    page: 'browse',
    answers: { install_mod: () => refused.promise },
  });
  find(root, (node) => node.getAttribute('aria-label') === 'Install Beta').click();
  await flush();
  showPage({ ...GAME, page: 'collections' });
  refused.reject({ code: 'DIGEST_MISMATCH', message: 'changed' });
  await flush();
  assert.match(findByTestId(document.body, 'toast').textContent, /^Beta: The archive changed/);
});

test('a refusal on the page that shows the mod stays on its button', async () => {
  const { root } = await mount({
    page: 'browse',
    answers: {
      install_mod: () => {
        throw { code: 'DIGEST_MISMATCH', message: 'changed' };
      },
    },
  });
  const button = find(root, (node) => node.getAttribute('aria-label') === 'Install Beta');
  button.click();
  await flush();
  assert.equal(button.dataset.state, 'blocked');
  assert.equal(findByTestId(document.body, 'toast'), null);
});

test('Home shows no counts before the mods load or when they do not', async () => {
  const { root } = await mount({
    answers: {
      browse: () => {
        throw { code: 'BACKEND_FAILED', message: 'no' };
      },
    },
  });
  assert.equal(findByTestId(root, 'library-summary').hidden, true);
});

test('Home counts no pinned update, and new counts keep the focused link', async () => {
  let packages = [{ ...PACKAGES[0], pinned: true }];
  const { root } = await mount({
    page: 'browse',
    answers: {
      browse: ({ filters }) => browseAnswer(MODS, packages, filters),
      install_mod: { operationId: 'op-1' },
    },
  });
  showPage({ ...GAME, page: 'home' });
  await flush();
  const updates = findByTestId(root, 'summary-updates');
  assert.equal(updates.textContent, '0 updates');
  assert.equal(updates.href, pageHref(GAME, 'installed'));
  packages = PACKAGES;
  showPage({ ...GAME, page: 'browse' });
  await flush();
  find(root, (node) => node.getAttribute('aria-label') === 'Install Beta').click();
  showPage({ ...GAME, page: 'home' });
  updates.focus();
  await flush();
  assert.equal(findByTestId(root, 'summary-updates'), updates);
  assert.equal(updates.textContent, '1 update');
});

test('a collection install that meets an interrupted operation offers Recover', async () => {
  const { root } = await mount({
    page: 'collections',
    answers: {
      install_collection: () => {
        throw { code: 'PENDING_TRANSACTION', message: 'interrupted' };
      },
    },
  });
  await flush();
  findByTestId(root, 'collection-install-main-extras').click();
  await flush();
  assert.ok(findByTestId(root, 'library-recover'));
});

test('Recover, the suggestion and the installer wizard show on every page', async () => {
  const { root } = await mount({
    page: 'installed',
    packages: [],
    answers: {
      pick_archive: 'C:/mods/wizard.zip',
      fomod_installer: { moduleName: 'Wizard', steps: [] },
      collection_suggestion: {
        suggestion: {
          bucket: 'main',
          id: 'essentials',
          name: 'Essentials',
          mods: [{ id: 'beta', name: 'Beta' }],
        },
      },
      install_mod: () => {
        throw { code: 'PENDING_TRANSACTION', message: 'interrupted' };
      },
    },
  });
  findByTestId(root, 'library-install-archive').click();
  await flush();
  showPage({ ...GAME, page: 'browse' });
  await flush();
  find(root, (node) => node.getAttribute('aria-label') === 'Install Beta').click();
  await flush();
  for (const page of PAGES) {
    showPage({ ...GAME, page });
    assert.ok(findByTestId(root, 'library-recover'), `Recover on ${page}`);
    assert.ok(findByTestId(root, 'collection-suggestion'), `suggestion on ${page}`);
    assert.equal(findAllByClass(root, 'modn-fomod').length, 1, `wizard on ${page}`);
  }
});

test('another game, a new Nexus link or a closed view needs a new view', async () => {
  const { controller } = await mount({ nxm: 'nxm-1' });
  assert.equal(showPage({ ...GAME, page: 'browse', nxm: null }), true);
  assert.equal(showPage({ ...GAME, page: 'home', nxm: 'nxm-1' }), true, 'Back to the opened link');
  assert.equal(showPage({ ...GAME, page: 'home', nxm: 'nxm-2' }), false);
  assert.equal(showPage({ ...GAME, gameId: 'other', page: 'home' }), false);
  assert.equal(showPage({ ...GAME, path: 'D:/game', page: 'home' }), false);
  controller.abort();
  assert.equal(showPage({ ...GAME, page: 'browse' }), false);
});
