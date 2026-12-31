import assert from 'node:assert/strict';
import test from 'node:test';

import { render as renderMod } from '../../ui/js/online.js';
import { staleText } from '../../ui/js/library/online.js';
import { lastPageHref, onlineHref } from '../../ui/js/library/pages.js';
import { parseRoute } from '../../ui/js/route.js';
import {
  deferred,
  findAllByClass,
  findByTestId,
  fire,
  flush,
  installDom,
  installWindow,
} from './support/fake-dom.mjs';
import { GAME, mountGame } from './support/game-view.mjs';

const SITE = { id: 'thunderstore', name: 'Thunderstore' };
const PATH = '?path=C%3A%2Fgame';

function entry(name, more = {}) {
  return {
    package: `Team/${name}`,
    name,
    author: 'Team',
    summary: `${name} for the sea.`,
    version: null,
    page_url: `https://thunderstore.io/c/valheim/p/Team/${name}/`,
    image_url: null,
    categories: ['Mods', 'Tools', 'Ships', 'Fourth'],
    downloads: 4200,
    rating: 1,
    updated_on: '2026-10-28',
    deprecated: false,
    adult: false,
    catalog: null,
    ...more,
  };
}

function found(entries, more = {}) {
  return { entries, has_more: false, total: entries.length, stale_seconds: null, ...more };
}

async function mount(answers = {}, page = 'online') {
  const view = await mountGame({
    page: 'home',
    answers: {
      online_source: { provider: SITE },
      online_categories: { categories: [{ id: '17', name: 'Mods' }, { id: '24', name: 'Tools' }] },
      search_online: found([entry('Boats'), entry('Rafts')]),
      auto_images: { enabled: false },
      ...answers,
    },
  });
  await flush();
  if (page) {
    window.location.hash = `#/game/demo/${page}${PATH}`;
    await flush();
  }
  const searches = () =>
    view.calls.filter((call) => call.command === 'search_online').map((call) => call.args.search);
  const by = (testId) => findByTestId(view.root, testId);
  return { ...view, searches, by };
}

function watchImages() {
  const created = [];
  const create = document.createElement;
  document.createElement = (tag) => {
    const node = create.call(document, tag);
    if (tag === 'img') {
      created.push(node);
    }
    return node;
  };
  return created;
}

const names = (root) => findAllByClass(root, 'modn-tile__name').map((node) => node.textContent);

test('the page of the online site has its name, and only a game with a site shows the link', async () => {
  const { by, searches, root } = await mount({}, null);
  assert.equal(by('page-online').hidden, false);
  assert.equal(by('page-online').textContent, 'Thunderstore');
  assert.equal(searches().length, 0, 'Modn asks the site only when the page opens');
  window.location.hash = `#/game/demo/online${PATH}`;
  await flush();
  assert.equal(by('page-title').textContent, 'Thunderstore');
  assert.equal(searches().length, 1);
  assert.deepEqual(names(root), ['Boats', 'Rafts']);
  assert.match(by('online-notice').textContent, /Thunderstore.*does not review/);
  assert.equal(by('online-count').textContent, '2 mods');

  const source = deferred();
  const late = await mount({ online_source: () => source.promise });
  assert.equal(late.by('page-title').textContent, 'Online');
  source.resolve({ provider: SITE });
  await flush();
  assert.equal(late.by('page-title').textContent, 'Thunderstore');

  const plain = await mount({ online_source: { provider: null } }, null);
  assert.equal(plain.by('page-online').hidden, true);
  const broken = await mount({ online_source: () => Promise.reject(new Error('no')) }, null);
  assert.equal(broken.by('page-online').hidden, true);
});

test('a tile shows the facts of the site and marks a mod that needs care', async () => {
  const care = entry('Old', {
    downloads: null,
    rating: null,
    updated_on: null,
    categories: [],
    deprecated: true,
    adult: true,
    catalog: { bucket: 'main', mod: 'old-mod', name: 'Old Mod' },
  });
  const { by, root } = await mount({ search_online: found([entry('Boats', { downloads: 1 }), care, entry('New', { downloads: 0 })]),
  });
  const [facts, none, unused] = findAllByClass(root, 'modn-tile__state').map((node) => node.textContent);
  assert.equal(facts, `1 download · Rating 1 · Updated ${new Date('2026-10-28T00:00:00').toLocaleDateString()}`);
  assert.equal(none, '');
  assert.match(unused, /^0 downloads/);
  const tags = (name) =>
    findAllByClass(by(`online-tile-Team/${name}`), 'modn-tag').map((node) => node.textContent);
  assert.deepEqual(tags('Boats'), ['Mods', 'Tools', 'Ships']);
  assert.deepEqual(tags('Old'), ['Deprecated', 'Adult content', 'Also in main']);
  assert.equal(
    findByTestId(by('online-tile-Team/Old'), 'online-tile-details').href,
    `#/game/demo/online/Team/Old${PATH}`,
  );
});

test('the text goes to the site only on submit, and each filter starts at page 1', async () => {
  const { by, searches } = await mount({ search_online: found([entry('Boats')], { has_more: true }) });
  by('online-search').value = '  boats ';
  fire(by('online-search'), 'input');
  await flush();
  assert.equal(searches().length, 1);
  let submitted = false;
  fire(by('online-search-submit').parentNode, 'submit', {
    preventDefault: () => {
      submitted = true;
    },
  });
  assert.ok(submitted, 'the form does not reload the window');
  await flush();
  assert.equal(searches().at(-1).text, 'boats');

  window.location.hash = by('online-next').href;
  await flush();
  assert.equal(searches().at(-1).page, 2);
  assert.equal(searches().at(-1).text, 'boats', 'paging keeps the search');
  by('online-category-24').checked = true;
  fire(by('online-category-24'), 'change');
  await flush();
  assert.deepEqual(
    [searches().at(-1).page, searches().at(-1).categories, searches().at(-1).text],
    [1, ['24'], 'boats'],
  );
  by('online-search').value = 'rafts';
  by('online-deprecated').checked = true;
  fire(by('online-deprecated'), 'change');
  await flush();
  const wanted = { text: 'rafts', categories: ['24'], sort: 'updated', page: 1 };
  assert.deepEqual(searches().at(-1), { ...wanted, deprecated: true, adult: false });
  by('online-adult').checked = true;
  fire(by('online-adult'), 'change');
  await flush();
  by('online-search').value = 'ships';
  by('online-sort').value = 'downloads';
  fire(by('online-sort'), 'change');
  await flush();
  assert.deepEqual(searches().at(-1), {
    ...wanted,
    text: 'ships',
    sort: 'downloads',
    deprecated: true,
    adult: true,
  });

  window.location.hash = `#/game/demo/online${PATH}`;
  await flush();
  const state = [by('online-search').value, by('online-adult').checked, by('online-sort').value];
  assert.deepEqual(state, ['', false, 'updated'], 'the controls follow the route');
});

test('the route holds the online filters, and a wrong value counts as no filter', () => {
  const route = parseRoute(
    `#/game/demo/online${PATH}&q=+boats+&category=17&category=17&category=24&sort=rating&page=3&deprecated=1&adult=1`,
  );
  assert.deepEqual(route.filters, {
    text: 'boats',
    categories: ['17', '24'],
    sort: 'rating',
    page: 3,
    deprecated: true,
    adult: true,
  });
  const wrong = parseRoute(`#/game/demo/online${PATH}&sort=name&page=10001&deprecated=yes`);
  assert.deepEqual(wrong.filters, {
    text: '',
    categories: [],
    sort: 'updated',
    page: 1,
    deprecated: false,
    adult: false,
  });
  const long = parseRoute(`#/game/demo/online${PATH}&q=${'x'.repeat(201)}`);
  assert.equal(long.filters.text.length, 200);
  assert.deepEqual(parseRoute(onlineHref(GAME, 'Te am/Boats')), {
    view: 'online',
    gameId: 'demo',
    package: 'Te am/Boats',
    path: 'C:/game',
  });
});

test('an old answer says its age', async () => {
  assert.equal(staleText(null, 'X'), '');
  assert.match(staleText(10, 'X'), /^X does not answer\. .* a minute ago\.$/);
  assert.match(staleText(7199, 'X'), /2 hours ago/);
  assert.match(staleText(1800, 'X'), /30 minutes ago/);
  assert.match(staleText(5400, 'X'), /90 minutes ago/);
  assert.match(staleText(7200, 'X'), /2 hours ago/);
  assert.match(staleText(2 * 86400, 'X'), /2 days ago/);
  const { by } = await mount({ search_online: found([entry('Boats')], { stale_seconds: 7200 }) });
  assert.match(by('online-status').textContent, /Thunderstore does not answer.*2 hours ago/);
});

test('a failure clears the list and Try again repeats the search', async () => {
  let answer = () => found([entry('Boats')], { has_more: true });
  const { by, root, searches } = await mount({ search_online: () => answer() });
  answer = () => Promise.reject({ code: 'PROVIDER_UNAVAILABLE' });
  window.location.hash = `#/game/demo/online${PATH}&page=2`;
  await flush();
  assert.match(by('online-status').textContent, /does not answer/);
  assert.ok(by('online-status').classList.contains('modn-status--error'));
  assert.deepEqual(names(root), []);
  assert.equal(by('online-count').textContent, '');
  assert.equal(by('online-pager').hidden, true);
  assert.equal(by('online-retry').hidden, false);
  assert.equal(by('online-grid').getAttribute('aria-busy'), null);

  answer = () => found([]);
  fire(by('online-retry'), 'click');
  await flush();
  assert.equal(searches().at(-1).page, 2);
  assert.equal(by('online-status').textContent, '');
  assert.ok(!by('online-status').classList.contains('modn-status--error'));
  assert.equal(by('online-retry').hidden, true);
  assert.ok(by('online-empty'));
  assert.equal(by('online-pager').hidden, false, 'an empty later page leads back');
});

test('the page loads the images that the tiles show, and stops them when the user leaves', async () => {
  let notify = () => {};
  const observed = [];
  globalThis.IntersectionObserver = class {
    constructor(callback) {
      notify = callback;
    }
    observe(target) {
      observed.push(target);
    }
    disconnect() {}
  };
  const url = 'https://ccdn.thunderstore.io/boats.png';
  const waiting = deferred();
  const { calls, controller } = await mount({
    auto_images: { enabled: true },
    search_online: found([entry('Boats', { image_url: url }), entry('Rafts')]),
    load_online_images: () => waiting.promise,
  });
  assert.equal(observed.length, 1, 'a mod without an image asks for nothing');
  notify(observed.map((target) => ({ target, isIntersecting: true })));
  await flush();
  const loads = calls.filter((call) => call.command === 'load_online_images');
  assert.deepEqual(loads.map((call) => call.args.urls), [[url]]);
  controller.abort();
  const cancel = calls.find((call) => call.command === 'cancel_thumbnails');
  assert.equal(cancel.args.batchId, loads[0].args.batchId);

  observed.length = 0;
  const shown = await mount({
    auto_images: { enabled: true },
    search_online: found([entry('Boats', { image_url: url })]),
    load_online_images: [{ url, src: 'media:boats' }],
  });
  const tile = shown.by('online-tile-Team/Boats');
  assert.equal(findByTestId(tile, 'online-tile-details').getAttribute('aria-label'), 'Open details for Boats');
  const created = watchImages();
  notify(observed.map((target) => ({ target, isIntersecting: true })));
  await flush();
  assert.equal(created[0].src, 'media:boats');
  fire(created[0], 'load');
  assert.equal(findAllByClass(tile, 'modn-tile__image').length, 1);
});

test('a late answer does not replace the newer one', async () => {
  const slow = deferred();
  let answer = () => slow.promise;
  const { root } = await mount({ search_online: () => answer() });
  answer = () => found([entry('Newer')]);
  window.location.hash = `#/game/demo/online${PATH}&q=newer`;
  await flush();
  slow.resolve(found([entry('Late')]));
  await flush();
  assert.deepEqual(names(root), ['Newer']);
});

test('a late failure does not replace the newer list', async () => {
  const slow = deferred();
  let answer = () => slow.promise;
  const { by, root } = await mount({ search_online: () => answer() });
  answer = () => found([entry('Newer')]);
  window.location.hash = `#/game/demo/online${PATH}&q=newer`;
  await flush();
  slow.reject({ code: 'PROVIDER_UNAVAILABLE' });
  await flush();
  assert.deepEqual(names(root), ['Newer']);
  assert.equal(by('online-status').textContent, '');
});

test('text that waits in the Browse search never reaches the site', async () => {
  const { by, timers, searches } = await mount({
    search_online: found([entry('Boats')], { has_more: true }),
  }, 'browse');
  by('library-search').value = 'secret';
  fire(by('library-search'), 'input');
  window.location.hash = `#/game/demo/online${PATH}`;
  await flush();
  for (const run of [...timers.values()]) {
    run();
  }
  await flush();
  assert.ok(!window.location.hash.includes('secret'), window.location.hash);
  assert.ok(!by('online-next').href.includes('secret'));
  assert.deepEqual(searches().map((search) => search.text), ['']);
});

test('an answer that arrives after the user left the page changes nothing', async () => {
  const slow = deferred();
  const { by, calls, root } = await mount({ search_online: () => slow.promise });
  assert.equal(by('online-grid').getAttribute('aria-busy'), 'true');
  const status = by('online-status');
  window.location.hash = `#/game/demo/browse${PATH}`;
  await flush();
  slow.resolve(found([entry('Late')], { has_more: true }));
  await flush();
  assert.ok(!status.classList.contains('modn-status--error'), status.textContent);
  assert.ok(!calls.some((call) => call.command === 'online_categories'));
  assert.deepEqual(names(root), []);
});

test('Try again also refreshes an old answer, and keeps the focus on the page', async () => {
  let age = 7200;
  const { by, searches } = await mount({
    search_online: () => found([entry('Boats')], { stale_seconds: age }),
  });
  assert.equal(by('online-retry').hidden, false);
  age = null;
  by('online-retry').focus();
  fire(by('online-retry'), 'click');
  assert.equal(document.activeElement, by('online-status'));
  await flush();
  assert.equal(searches().length, 2);
  assert.equal(by('online-retry').hidden, true);
  assert.equal(by('online-status').getAttribute('role'), 'status');
  assert.equal(by('online-count').getAttribute('role'), 'status');
});

test('the user can choose as many categories as the site search takes', async () => {
  const categories = Array.from({ length: 17 }, (_, index) => ({ id: `c${index}`, name: `C${index}` }));
  const { by, searches } = await mount({ online_categories: { categories } });
  const route = (count) =>
    `#/game/demo/online${PATH}${categories.slice(0, count).map(({ id }) => `&category=${id}`).join('')}`;
  window.location.hash = route(15);
  await flush();
  assert.equal(by('online-category-c16').disabled, false);
  assert.equal(by('online-categories-full').hidden, true);
  window.location.hash = route(16);
  await flush();
  assert.equal(by('online-category-c16').disabled, true);
  assert.equal(by('online-category-c0').disabled, false);
  assert.equal(by('online-categories-full').hidden, false);
  window.location.hash = route(17);
  await flush();
  assert.equal(searches().at(-1).categories.length, 16);
});

test('an empty page after the last one does not blame the search', async () => {
  const { by } = await mount({ search_online: found([]) });
  assert.match(by('online-empty').textContent, /No mods match your search/);
  window.location.hash = `#/game/demo/online${PATH}&page=9`;
  await flush();
  assert.match(by('online-empty').textContent, /This page has no mods/);
});

test('a search that answers reads the categories once, and again after a failure', async () => {
  let fails = true;
  const { by, calls } = await mount({
    online_categories: () =>
      fails ? Promise.reject(new Error('no')) : { categories: [{ id: '17', name: 'Mods' }] },
  });
  const reads = () => calls.filter((call) => call.command === 'online_categories').length;
  assert.equal(by('online-categories').hidden, true);
  fails = false;
  window.location.hash = `#/game/demo/online${PATH}&category=17`;
  await flush();
  assert.equal(by('online-categories').hidden, false);
  assert.equal(by('online-category-17').checked, true);
  window.location.hash = `#/game/demo/online${PATH}`;
  await flush();
  assert.equal(by('online-category-17').checked, false);
  assert.equal(reads(), 2);
});

async function openMod(answers = {}) {
  installDom();
  const images = watchImages();
  const calls = [];
  const replies = { load_online_images: [], list_packages: [], ...answers };
  installWindow({
    invoke: async (command, args) => {
      calls.push({ command, args });
      const reply = replies[command] ?? {};
      return typeof reply === 'function' ? reply(args) : reply;
    },
  });
  const root = document.createElement('div');
  const controller = new AbortController();
  const rendered = renderMod(root, { ...GAME, package: 'Team/Boats' }, controller.signal);
  await flush();
  return { root, calls, controller, images, rendered, by: (testId) => findByTestId(root, testId) };
}

function details(more = {}, versions = [{ version: '1.2.0', released_on: '2026-10-28', size: null }]) {
  return {
    provider: SITE,
    entry: entry('Boats', { version: '1.2.0', ...more }),
    description: null,
    versions,
    stale_seconds: null,
  };
}

test('the page of an online mod shows its facts and opens its own page on the site', async () => {
  const versions = Array.from({ length: 12 }, (_, index) => ({
    version: `1.${12 - index}.0`,
    released_on: index === 0 ? '2026-10-28' : null,
    size: null,
  }));
  const { root, by, calls } = await openMod({ online_mod: details({}, versions) });
  assert.equal(findAllByClass(root, 'modn-details__title')[0].textContent, 'Boats');
  assert.equal(by('online-mod-status').textContent, '');
  assert.equal(by('online-mod-description').textContent, 'Boats for the sea.');
  const facts = by('details-meta').textContent;
  for (const fact of ['Team', '1.2.0', (4200).toLocaleString(), 'Fourth', 'Thunderstore']) {
    assert.ok(facts.includes(fact), `${fact} in ${facts}`);
  }
  assert.match(by('online-versions').textContent, /1\.12\.0.*1\.3\.0.*And 2 older versions\./);
  assert.equal(by('online-mod-note').textContent, 'Modn does not review the mods of Thunderstore.');
  assert.equal(by('online-open-catalog'), null);
  assert.equal(by('online-back').href, lastPageHref(GAME));
  fire(by('online-open-site'), 'click');
  assert.equal(calls.at(-1).args.url, 'https://thunderstore.io/c/valheim/p/Team/Boats/');
});

test('an online mod that a bucket has leads to the bucket mod', async () => {
  const catalog = { bucket: 'main', mod: 'better-boats', name: 'Better Boats' };
  const { by } = await openMod({
    online_mod: details({ catalog, summary: '', downloads: null, rating: null }, []),
  });
  assert.equal(by('online-open-catalog').textContent, 'Open Better Boats');
  assert.equal(by('online-open-catalog').href, `#/game/demo/mod/better-boats${PATH}`);
  assert.match(by('online-mod-note').textContent, /does not review.*bucket main has this mod too/);
  assert.match(by('online-mod-description').textContent, /no description on Thunderstore/);
  assert.ok(!by('details-meta').textContent.includes('Downloads'));
  assert.equal(by('online-mod-status').textContent, '');
  assert.equal(by('online-versions'), null);
});

test('the page of an online mod loads one image and stops it when the user leaves', async () => {
  const url = 'https://ccdn.thunderstore.io/boats.png';
  const waiting = deferred();
  const view = await openMod({
    online_mod: details({ image_url: url }),
    load_online_images: () => waiting.promise,
  });
  const load = view.calls.find((call) => call.command === 'load_online_images');
  assert.deepEqual(load.args.urls, [url]);
  view.controller.abort();
  const cancel = view.calls.find((call) => call.command === 'cancel_thumbnails');
  assert.equal(cancel.args.batchId, load.args.batchId);
  waiting.resolve([{ url, src: 'media:boats' }]);
  await flush();
  assert.equal(findAllByClass(view.root, 'modn-details__image').length, 0);

  const failed = await openMod({ online_mod: () => Promise.reject({ code: 'MOD_NOT_FOUND' }) });
  assert.match(failed.by('online-mod-status').textContent, /could not find this mod/);
  assert.ok(failed.by('online-mod-status').classList.contains('modn-status--error'));
});

test('the page of an online mod puts its image in place of the letters', async () => {
  const url = 'https://ccdn.thunderstore.io/boats.png';
  const { root, images } = await openMod({
    online_mod: details({ image_url: url }),
    load_online_images: [{ url, src: 'media:boats' }],
  });
  assert.deepEqual(images.map((image) => image.src), ['media:boats']);
  assert.equal(findAllByClass(root, 'modn-details__stage--empty').length, 1);
  fire(images[0], 'load');
  const [image] = findAllByClass(root, 'modn-details__image');
  assert.equal(image.alt, 'Boats image');
  assert.equal(findAllByClass(root, 'modn-details__stage--empty').length, 0);
});

test('the page of an online mod marks a mod that needs care and says the age of its answer', async () => {
  const { root, by } = await openMod({
    online_mod: { ...details({ deprecated: true, adult: true }), stale_seconds: 7200 },
  });
  const marks = findAllByClass(root, 'modn-tile__warning').map((node) => node.textContent);
  assert.deepEqual(marks, ['Deprecated', 'Adult content']);
  assert.match(by('online-mod-status').textContent, /Thunderstore does not answer.*2 hours ago/);
});

test('the page of an online mod ignores an answer after the user left', async () => {
  for (const finish of ['resolve', 'reject']) {
    const slow = deferred();
    const { by, controller, rendered } = await openMod({ online_mod: () => slow.promise });
    assert.equal(by('online-mod-status').getAttribute('role'), 'status');
    controller.abort();
    slow[finish](details());
    await rendered;
    assert.equal(by('online-mod-status').textContent, 'Loading mod…', finish);
    assert.equal(by('online-mod-note'), null);
  }
});
