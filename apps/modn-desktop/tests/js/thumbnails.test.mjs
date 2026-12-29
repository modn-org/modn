import assert from 'node:assert/strict';
import test from 'node:test';

import { createImageSetting } from '../../ui/js/home/image-setting.js';
import { createModGrid } from '../../ui/js/library/grid.js';
import { createThumbnails } from '../../ui/js/library/thumbnails.js';
import {
  deferred,
  findAllByClass,
  findByTestId,
  flush,
  installDom,
  installWindow,
} from './support/fake-dom.mjs';

const CTX = { gameId: 'demo', path: 'C:/game' };
const VIEW = { filter: 'all', query: '' };

function model(modId, hasImage = true) {
  return {
    key: `catalog-main-${modId}`,
    modId,
    name: modId,
    version: '1.0',
    bucket: 'main',
    hasImage,
    installedPackage: null,
  };
}

function setUp({ enabled = true, load } = {}) {
  installDom();
  const calls = [];
  const observed = new Set();
  let notify = () => {};
  globalThis.IntersectionObserver = class {
    constructor(callback) {
      notify = callback;
    }
    observe(target) {
      observed.add(target);
    }
    disconnect() {
      observed.clear();
    }
  };
  installWindow({
    invoke: async (command, args) => {
      if (command === 'auto_images') {
        return { enabled };
      }
      calls.push({ command, ...args });
      return command === 'load_thumbnails' ? load(args) : null;
    },
  });
  const thumbnails = createThumbnails(CTX);
  const grid = createModGrid(CTX, { onChanged() {}, operations: new Map(), thumbnails });
  const arts = () => findAllByClass(grid.element, 'modn-tile__art');
  return {
    calls,
    grid,
    observed,
    thumbnails,
    arts,
    scroll(targets, isIntersecting = true) {
      notify(targets.map((target) => ({ target, isIntersecting })));
    },
    batches: () => calls.filter((call) => call.command === 'load_thumbnails'),
  };
}

const served = ({ mods }) => mods.map((mod) => ({ ...mod, src: `media:${mod.modId}` }));

const imageOf = (art) => findAllByClass(art, 'modn-tile__image')[0] ?? null;

function finishLoad(constructed) {
  for (const image of constructed.splice(0)) {
    for (const listener of image.listeners.get('load') || []) {
      listener();
    }
  }
}

function trackImages() {
  const images = [];
  const create = document.createElement;
  document.createElement = (tag) => {
    const node = create(tag);
    if (tag === 'img') {
      images.push(node);
    }
    return node;
  };
  return images;
}

test('only tiles near the viewport load, and the initials stay until the image is ready', async () => {
  const page = setUp({ load: served });
  const images = trackImages();
  page.grid.show([model('near'), model('far'), model('plain', false)], VIEW);
  await flush();
  assert.equal(page.observed.size, 2, 'a mod without an image is never observed');
  const [near, far] = page.arts();
  page.scroll([near]);
  await flush();

  assert.deepEqual(page.batches().map((call) => call.mods), [[{ bucket: 'main', modId: 'near' }]]);
  assert.equal(imageOf(near), null, 'the initials stay while the image loads');
  finishLoad(images);
  assert.equal(imageOf(near).src, 'media:near');
  assert.equal(findAllByClass(near, 'modn-tile__initials').length, 0);
  assert.equal(imageOf(far), null);

  page.grid.show([model('near')], VIEW);
  assert.equal(imageOf(page.arts()[0]).src, 'media:near', 'a new grid reuses the image');
  assert.equal(page.batches().length, 1);
});

test('a failed image keeps the initials and is not asked for again', async () => {
  const page = setUp({ load: ({ mods }) => served({ mods: mods.slice(1) }) });
  const images = trackImages();
  page.grid.show([model('changed'), model('good')], VIEW);
  await flush();
  page.scroll(page.arts());
  await flush();
  finishLoad(images);
  const [changed, good] = page.arts();
  assert.equal(findAllByClass(changed, 'modn-tile__initials').length, 1);
  assert.ok(imageOf(good));
  page.scroll([changed]);
  await flush();
  assert.equal(page.batches().length, 1);
});

test('an image that does not decode keeps the initials and is not asked for again', async () => {
  const page = setUp({ load: served });
  const images = trackImages();
  page.grid.show([model('broken')], VIEW);
  await flush();
  page.scroll(page.arts());
  await flush();
  for (const listener of images[0].listeners.get('error')) {
    listener();
  }
  page.scroll(page.arts());
  await flush();
  assert.equal(findAllByClass(page.grid.element, 'modn-tile__initials').length, 1);
  assert.equal(page.batches().length, 1);
});

test('a tile that returns while its batch runs is not asked for twice', async () => {
  const pending = deferred();
  const page = setUp({ load: () => pending.promise });
  page.grid.show([model('alpha')], VIEW);
  await flush();
  page.scroll(page.arts());
  page.scroll(page.arts(), false);
  page.scroll(page.arts());
  await flush();
  assert.equal(page.batches().length, 1);
});

test('a new grid and a closed view stop watching the old tiles', async () => {
  const page = setUp({ load: served });
  page.grid.show([model('alpha'), model('beta')], VIEW);
  await flush();
  assert.equal(page.observed.size, 2);
  page.grid.show([model('gamma')], VIEW);
  assert.deepEqual([...page.observed], page.arts());
  page.thumbnails.destroy();
  assert.equal(page.observed.size, 0);
});

test('an offline host leaves every tile with its initials', async () => {
  const page = setUp({
    load: () => Promise.reject({ code: 'DOWNLOAD_FAILED' }),
  });
  page.grid.show([model('alpha')], VIEW);
  await flush();
  page.scroll(page.arts());
  await flush();
  assert.equal(findAllByClass(page.grid.element, 'modn-tile__initials').length, 1);
});

test('with automatic images off no tile is observed or loaded', async () => {
  const page = setUp({ enabled: false, load: served });
  page.grid.show([model('alpha')], VIEW);
  await flush();
  assert.equal(page.observed.size, 0);
  assert.deepEqual(page.calls, []);
});

test('a closed view cancels its batches and starts no other', async () => {
  const pending = deferred();
  const page = setUp({ load: () => pending.promise });
  const images = trackImages();
  page.grid.show(Array.from({ length: 30 }, (_, index) => model(`mod-${index}`)), VIEW);
  await flush();
  page.scroll(page.arts());
  await flush();
  const running = page.batches();
  assert.deepEqual(running.map((call) => call.mods.length), [8, 8], 'two batches at a time');

  page.thumbnails.destroy();
  const cancelled = page.calls.filter((call) => call.command === 'cancel_thumbnails');
  assert.deepEqual(
    cancelled.map((call) => call.batchId),
    running.map((call) => call.batchId),
  );
  pending.resolve([{ bucket: 'main', modId: 'mod-0', src: 'media:mod-0' }]);
  await flush();
  assert.equal(page.batches().length, 2);
  assert.equal(images.length, 0, 'a late answer creates no image');
});

test('a tile that scrolls away before its batch starts is not loaded', async () => {
  const pending = deferred();
  const page = setUp({ load: () => pending.promise });
  page.grid.show(Array.from({ length: 17 }, (_, index) => model(`mod-${index}`)), VIEW);
  await flush();
  page.scroll(page.arts());
  page.scroll([page.arts()[16]], false);
  pending.resolve([]);
  await flush();
  assert.equal(page.batches().length, 2);
});

test('the image setting saves the choice, names the risk and restores a failed change', async () => {
  installDom();
  const saved = [];
  let fail = false;
  installWindow({
    invoke: async (command, args) => {
      if (command === 'set_auto_images') {
        if (fail) {
          throw { code: 'IO_ERROR' };
        }
        saved.push(args.enabled);
        return { enabled: args.enabled };
      }
      return { enabled: true };
    },
  });
  const card = createImageSetting();
  await card.ready;
  assert.match(card.textContent, /sees your IP address/);
  const box = findByTestId(card, 'auto-images');
  assert.equal(box.checked, true);
  const choose = async (checked) => {
    box.checked = checked;
    for (const listener of box.listeners.get('change')) {
      listener();
    }
    await flush();
  };
  await choose(false);
  assert.deepEqual(saved, [false]);
  assert.equal(box.checked, false);
  fail = true;
  await choose(true);
  assert.equal(box.checked, false, 'a failed change keeps the stored choice');
  assert.notEqual(findByTestId(card, 'auto-images-problem').textContent, '');
});
