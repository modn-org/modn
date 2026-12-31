import assert from 'node:assert/strict';
import test from 'node:test';

import { render } from '../../ui/js/collection.js';
import { parseRoute } from '../../ui/js/route.js';
import { collectionHref } from '../../ui/js/library/pages.js';
import {
  deferred,
  findAllByClass,
  findByTestId,
  fire,
  flush,
  installDom,
  installWindow,
  lastToast,
} from './support/fake-dom.mjs';

const CTX = { gameId: 'demo', path: 'C:/game', bucket: 'friends', collectionId: 'starter' };
const COLLECTION = {
  bucket: 'friends',
  id: 'starter',
  name: 'Starter Kit',
  summary: 'Three mods.',
  mods: ['beta', 'alpha', 'gone'],
};

function release(id, bucket = 'friends') {
  return { bucket, id, name: id.toUpperCase(), version: '2.0.0', blake3: `${id}-2`, sources: [] };
}

function owned(id, bucket = 'friends', archive = `${id}-2`) {
  return {
    id: `pkg-${id}`,
    version: '1.0.0',
    archive_blake3: archive,
    catalog: { bucket, game_id: 'demo', mod_id: id },
  };
}

async function open({ collection = COLLECTION, answers = {}, settled = true, ...lists } = {}) {
  const dom = installDom();
  const images = [];
  const create = dom.createElement;
  dom.createElement = (tag) => {
    const node = create(tag);
    if (tag === 'img') images.push(node);
    return node;
  };
  const calls = [];
  const replies = {
    list_collections: [{ ...collection, bucket: 'main', name: 'Another one' }, collection],
    catalog: [{ ...release('beta', 'main'), name: 'Not this one' }, release('alpha'), release('beta')],
    list_packages: [],
    auto_images: { enabled: false },
    ...lists,
    ...answers,
  };
  installWindow({
    invoke: async (command, args) => {
      calls.push({ command, args });
      const answer = replies[command] ?? {};
      return typeof answer === 'function' ? answer(args) : answer;
    },
  });
  const root = document.createElement('div');
  document.body.append(root);
  const controller = new AbortController();
  const rendered = render(root, CTX, controller.signal);
  await (settled ? rendered : flush());
  await flush();
  return {
    root,
    calls,
    images,
    replies,
    controller,
    find: (id) => findByTestId(root, id),
    text: (id) => findByTestId(root, id).textContent,
    of: (command) => calls.filter((call) => call.command === command),
  };
}

const stateOf = (tile) => findAllByClass(tile, 'modn-tile__state')[0].textContent;

test('the route of a collection names its bucket', () => {
  const href = collectionHref({ gameId: 'demo', path: 'C:/game' }, 'friends', 'starter');
  assert.equal(href, '#/game/demo/collections/friends/starter?path=C%3A%2Fgame');
  assert.deepEqual(parseRoute(href), { view: 'collection', ...CTX });
  assert.equal(parseRoute('#/game/demo/collections/friends').view, null);
});

test('a partly installed collection shows each mod in its order', async () => {
  const { root, text, find } = await open({ list_packages: [owned('alpha')] });
  assert.equal(findAllByClass(root, 'modn-details__title')[0].textContent, 'Starter Kit');
  assert.equal(text('collection-facts'), '3 mods from the bucket friends');
  assert.equal(text('collection-state'), '1 of 3 installed · 1 unavailable');
  const tiles = find('collection-mods').children;
  assert.deepEqual(
    tiles.map((tile) => [tile.dataset.testid, stateOf(tile)]),
    [
      ['mod-tile-beta', 'Not installed'],
      ['mod-tile-alpha', 'Installed'],
      ['mod-tile-gone', 'Unavailable'],
    ],
  );
  assert.equal(findAllByClass(tiles[0], 'modn-tile__name')[0].textContent, 'BETA');
  assert.equal(findAllByClass(root, 'modn-details__bar')[0].hidden, false);
  assert.match(tiles[2].textContent, /The bucket friends does not publish this mod/);
  assert.equal(findAllByClass(tiles[2], 'modn-button').length, 0);
});

test('install all takes only the mods that are missing', async () => {
  const { find, of } = await open({ list_packages: [owned('alpha', 'friends', 'alpha-1')] });
  find('collection-install').click();
  await flush();
  const [install] = of('install_collection');
  assert.equal(install.args.bucket, 'friends');
  assert.equal(install.args.collection, 'starter');
  assert.deepEqual(install.args.skip, ['alpha', 'gone'], 'an old version stays as it is');
});

test('a mod from another bucket does not count as a mod of the collection', async () => {
  const { text } = await open({ list_packages: [owned('alpha', 'main')] });
  assert.equal(text('collection-state'), '0 of 3 installed · 1 unavailable');
});

test('a complete collection has nothing to install', async () => {
  const { find, text } = await open({ list_packages: [owned('alpha'), owned('beta')] });
  assert.equal(text('collection-state'), '2 of 3 installed · 1 unavailable');
  assert.equal(find('collection-install').disabled, true);
});

test('native code asks first, and one undo removes the whole stack', async () => {
  const { find, of, replies, text } = await open({
    answers: {
      install_collection: ({ allowNativeInjector }) => {
        if (!allowNativeInjector) {
          throw {
            code: 'NATIVE_INJECTOR_NOT_ALLOWED',
            approval: { nativeInjector: true, executables: [], complete: true },
          };
        }
        replies.list_packages = [owned('alpha'), owned('beta')];
        return { operationId: 'op-1' };
      },
      undo: () => {
        replies.list_packages = [];
        return { operationId: 'op-2' };
      },
    },
  });
  find('collection-install').click();
  await flush(60);
  const [ask] = findAllByClass(document.body, 'modn-approval');
  assert.equal(ask.getAttribute('data-modn-protected'), 'approval');
  assert.equal(text('collection-state'), '0 of 3 installed · 1 unavailable');
  findAllByClass(ask, 'modn-approval__button')[0].click();
  await flush(60);
  assert.deepEqual(of('install_collection').map(({ args }) => args.allowNativeInjector), [false, true]);
  assert.equal(text('collection-state'), '2 of 3 installed · 1 unavailable');

  findAllByClass(lastToast(), 'modn-toast__action')[0].click();
  await flush(60);
  assert.deepEqual(of('undo').map(({ args }) => args.operationId), ['op-1']);
  assert.equal(text('collection-state'), '0 of 3 installed · 1 unavailable');
});

const press = async (toast) => {
  findAllByClass(toast, 'modn-toast__action')[0].click();
  await flush(60);
};

test('an undo can be undone, also after the page drew itself again', async () => {
  let count = 0;
  const done = () => ({ operationId: `op-${(count += 1)}` });
  const { find, of } = await open({ answers: { install_collection: done, undo: done } });
  find('collection-install').click();
  await flush(60);
  await press(lastToast());
  await press(lastToast());
  assert.deepEqual(of('undo').map(({ args }) => args.operationId), ['op-1', 'op-2']);
});

test('the undo of an install works while a later install is refused', async () => {
  let refused = false;
  const { find, of } = await open({
    answers: {
      install_collection: () => {
        if (refused) throw { code: 'CONFLICT' };
        refused = true;
        return { operationId: 'op-1' };
      },
      undo: { operationId: 'op-2' },
    },
  });
  find('collection-install').click();
  await flush(60);
  const toast = lastToast();
  find('collection-install').click();
  await flush(60);
  assert.equal(find('collection-install').disabled, true);
  await press(toast);
  assert.deepEqual(of('undo').map(({ args }) => args.operationId), ['op-1']);
});

test('a tile stops with the page', async () => {
  globalThis.IntersectionObserver = class {
    constructor(callback) {
      this.callback = callback;
    }
    observe(target) {
      this.callback([{ target, isIntersecting: true }]);
    }
    disconnect() {}
  };
  const install = deferred();
  const { find, controller, of } = await open({
    catalog: [{ ...release('alpha'), media: [{ url: 'x' }] }],
    answers: {
      auto_images: { enabled: true },
      load_thumbnails: () => new Promise(() => {}),
      install_mod: () => install.promise,
    },
  });
  delete globalThis.IntersectionObserver;
  findByTestId(find('collection-mods'), 'op-button').click();
  await flush();
  assert.equal(of('install_mod').length, 1);
  assert.equal(of('load_thumbnails').length, 1);
  controller.abort();
  install.resolve({ operationId: 'op-1' });
  await flush(60);
  assert.equal(of('cancel_thumbnails').length, 1);
  assert.equal(lastToast(), null);
});

test('the tool files that the user allows go to the install', async () => {
  const { find, of } = await open({
    answers: {
      install_collection: ({ allowExecutables }) => {
        if (allowExecutables.length === 0) {
          throw {
            code: 'APPROVAL_REQUIRED',
            approval: { nativeInjector: false, executables: ['tools/a.exe'], complete: true },
          };
        }
        return { operationId: 'op-1' };
      },
    },
  });
  find('collection-install').click();
  await flush(60);
  const [ask] = findAllByClass(document.body, 'modn-approval');
  findAllByClass(ask, 'modn-approval__button')[0].click();
  await flush(60);
  const installs = of('install_collection').map(({ args }) => args.allowExecutables);
  assert.deepEqual(installs, [[], ['tools/a.exe']]);
});

test('install all works again after the interrupted operation is recovered', async () => {
  let pending = true;
  const { find, of } = await open({
    answers: {
      install_collection: () => {
        if (pending) throw { code: 'PENDING_TRANSACTION' };
        return { operationId: 'op-1' };
      },
      recover: () => {
        pending = false;
        return { recovered: 1 };
      },
    },
  });
  find('collection-install').click();
  await flush(60);
  assert.equal(find('collection-install').disabled, true);
  find('library-recover').click();
  await flush(60);
  assert.equal(of('list_packages').length, 2, 'the page reads the mods again');
  assert.equal(find('collection-install').disabled, false);
  find('collection-install').click();
  await flush(60);
  assert.equal(of('install_collection').length, 2);
});

test('an older read does not replace a newer one', async () => {
  const slow = deferred();
  let reads = 0;
  const { find, text } = await open({
    list_packages: () => {
      reads += 1;
      if (reads === 2) return slow.promise;
      return reads === 1 ? [owned('alpha')] : [owned('alpha'), owned('beta')];
    },
    answers: { set_pin: {} },
  });
  const pin = findByTestId(find('collection-mods'), 'tile-pin');
  pin.click();
  await flush();
  pin.disabled = false;
  pin.click();
  await flush();
  assert.equal(text('collection-state'), '2 of 3 installed · 1 unavailable');
  slow.resolve([]);
  await flush();
  assert.equal(text('collection-state'), '2 of 3 installed · 1 unavailable');
});

test('a refusal stays when a read from before it ends', async () => {
  const slow = deferred();
  let reads = 0;
  const { find } = await open({
    list_packages: () => ((reads += 1) === 2 ? slow.promise : [owned('alpha')]),
    answers: {
      set_pin: {},
      install_collection: () => {
        throw { code: 'CONFLICT' };
      },
    },
  });
  const pin = findByTestId(find('collection-mods'), 'tile-pin');
  pin.click();
  await flush();
  find('collection-install').click();
  await flush(60);
  slow.resolve([owned('alpha')]);
  await flush();
  assert.equal(reads, 2);
  assert.equal(find('collection-install').disabled, true);
});

test('install all stops with the page', async () => {
  const install = deferred();
  const { find, controller } = await open({
    answers: { install_collection: () => install.promise },
  });
  find('collection-install').click();
  await flush();
  controller.abort();
  install.resolve({ operationId: 'op-1' });
  await flush(60);
  assert.equal(lastToast(), null);
});

const PICTURED = { ...COLLECTION, image: { url: 'https://x.invalid/a.png' } };

test('the page that closes stops its downloads and draws nothing more', async () => {
  const on = { enabled: true };
  const never = () => new Promise(() => {});
  const { controller, calls, of } = await open({
    collection: PICTURED,
    answers: { auto_images: on, load_collection_image: never },
  });
  const { batchId } = of('load_collection_image')[0].args;
  controller.abort();
  await flush();
  assert.deepEqual(calls.at(-1), { command: 'cancel_thumbnails', args: { batchId } });

  const answer = deferred();
  const late = await open({
    collection: PICTURED,
    answers: { auto_images: on, load_collection_image: () => answer.promise },
  });
  late.controller.abort();
  answer.resolve([{ index: 0, src: 'http://media/pin' }]);
  await flush();
  assert.equal(late.images.length, 0);

  const setting = deferred();
  const early = await open({ collection: PICTURED, answers: { auto_images: () => setting.promise } });
  early.controller.abort();
  setting.resolve(on);
  await flush();
  assert.equal(early.of('load_collection_image').length, 0, 'no download starts after the page');

  const slow = deferred();
  const closed = await open({ list_packages: () => slow.promise, settled: false });
  closed.controller.abort();
  slow.resolve([]);
  await flush();
  assert.equal(closed.find('collection-mods').children.length, 0);
});

test('the picture comes when a later read of the collection works', async () => {
  let failing = true;
  const { find, of } = await open({
    collection: PICTURED,
    list_packages: () => {
      if (failing) throw { code: 'PENDING_TRANSACTION' };
      return [];
    },
    answers: {
      auto_images: { enabled: true },
      load_collection_image: [{ index: 0, src: 'http://media/pin' }],
      recover: () => {
        failing = false;
        return { recovered: 1 };
      },
    },
  });
  assert.equal(of('load_collection_image').length, 0);
  find('library-recover').click();
  await flush(60);
  assert.equal(of('load_collection_image').length, 1);
});

test('the picture loads once, however often the page reads', async () => {
  const { find, of } = await open({
    collection: PICTURED,
    list_packages: [owned('alpha')],
    answers: {
      auto_images: { enabled: true },
      load_collection_image: [{ index: 0, src: 'http://media/pin' }],
    },
  });
  findByTestId(find('collection-mods'), 'tile-pin').click();
  await flush();
  assert.equal(of('list_packages').length, 2);
  assert.equal(of('load_collection_image').length, 1);
});

test('the picture loads on its own only while automatic images are on', async () => {
  const collection = { ...COLLECTION, image: { url: 'https://x.invalid/a.png' } };
  const load = { load_collection_image: [{ index: 0, src: 'http://media/pin' }] };
  const on = await open({ collection, answers: { ...load, auto_images: { enabled: true } } });
  const { batchId, ...wanted } = on.of('load_collection_image')[0].args;
  assert.deepEqual(wanted, { gameId: 'demo', bucket: 'friends', collection: 'starter' });
  assert.ok(batchId);
  assert.equal(on.find('collection-show-image').hidden, true);
  assert.equal(on.text('collection-art'), 'SK', 'the initials stay until the picture is there');
  const picture = on.images.find((image) => image.src === 'http://media/pin');
  fire(picture, 'load');
  assert.equal(on.find('collection-art').children[0], picture);

  const off = await open({ collection, answers: load });
  assert.equal(off.of('load_collection_image').length, 0);
  assert.equal(off.text('collection-art'), 'SK');
  off.find('collection-show-image').click();
  await flush();
  assert.equal(off.of('load_collection_image').length, 1);
  assert.equal(off.find('collection-show-image').hidden, true);

  const unknown = await open({
    collection,
    answers: {
      ...load,
      auto_images: () => {
        throw { code: 'STATE_ERROR' };
      },
    },
  });
  assert.equal(unknown.of('load_collection_image').length, 0);
  assert.equal(unknown.find('collection-show-image').hidden, false);

  const none = await open();
  assert.equal(none.find('collection-show-image').hidden, true);
  assert.equal(none.of('auto_images').length, 1, 'only the tiles ask for the setting');
});

test('a picture that fails says why and can be tried again', async () => {
  const collection = { ...COLLECTION, image: { url: 'https://x.invalid/a.png' } };
  const { root, find } = await open({
    collection,
    answers: {
      load_collection_image: () => {
        throw { code: 'DOWNLOAD_FAILED', message: 'no' };
      },
    },
  });
  find('collection-show-image').click();
  await flush();
  const note = findAllByClass(root, 'modn-collection__media')[0].children[2];
  assert.equal(note.hidden, false);
  assert.notEqual(note.textContent, '');
  assert.equal(find('collection-show-image').hidden, false);
});

test('an unknown collection and a failed read say so and offer no install', async () => {
  const unknown = await open({ list_collections: [] });
  assert.equal(
    unknown.text('collection-status'),
    'The selected buckets do not have this collection.',
  );
  assert.equal(findAllByClass(unknown.root, 'modn-details__bar')[0].hidden, true);

  const failed = await open({
    list_packages: () => {
      throw { code: 'PENDING_TRANSACTION', message: 'no' };
    },
  });
  assert.notEqual(failed.text('collection-status'), '');
  assert.ok(failed.find('library-recover'), 'an interrupted operation can be recovered here');
});

test('a mod that opens from a collection leads back to it', async () => {
  await open();
  const { lastPageHref } = await import('../../ui/js/library/pages.js');
  assert.equal(
    lastPageHref({ gameId: 'demo', path: 'C:/game' }),
    '#/game/demo/collections/friends/starter?path=C%3A%2Fgame',
  );
  assert.equal(lastPageHref({ gameId: 'demo', path: 'D:/game' }), '#/game/demo/browse?path=D%3A%2Fgame');
});
