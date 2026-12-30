import assert from 'node:assert/strict';
import test from 'node:test';

import { applyAppearance } from '../../ui/js/appearance.js';
import * as home from '../../ui/js/home.js';
import * as settings from '../../ui/js/settings.js';
import { createAccountsSection } from '../../ui/js/settings/accounts.js';
import { createAppearanceSection } from '../../ui/js/settings/appearance.js';
import { createBucketsSection } from '../../ui/js/settings/buckets.js';
import { catalogUpdateText } from '../../ui/js/settings/catalog-result.js';
import { createStorageSection } from '../../ui/js/settings/storage.js';
import { offerUpdate, receiveUpdateOffers } from '../../ui/js/settings/update-offer.js';
import { createUpdatesSection } from '../../ui/js/settings/updates.js';
import {
  deferred,
  findByTestId,
  fire,
  flush,
  installDom,
  installWindow,
  lastToast,
} from './support/fake-dom.mjs';

const CANCELLED = { code: 'CANCELLED' };
const MAIN = { present: true, name: 'main', release: 'v1', buckets: [] };
const LOADED = { version: '0.11.0', channel: 'stable', checkOnStartup: true };
const FOUND = { status: 'available', version: '0.12.0', notes: '', channel: 'stable' };

function screen() {
  const document = installDom();
  document.documentElement = { dataset: {} };
  const cancelled = [];
  const { window } = installWindow({
    invoke: async (command, args) => {
      if (command === 'cancel_run') {
        cancelled.push(args.runId);
      }
      return {};
    },
  });
  return { document, window, cancelled };
}

async function mounted(card) {
  document.body.append(card);
  await card.ready;
  return (id) => findByTestId(card, id);
}

test('a cancelled catalog update does not claim success', async () => {
  screen();
  const card = createBucketsSection({
    status: async () => MAIN,
    update: async () => {
      throw CANCELLED;
    },
  });
  const part = await mounted(card);
  part('settings-bucket-update').click();
  await flush();
  assert.equal(part('settings-buckets-note').textContent, '');
  assert.match(lastToast().textContent, /Cancelled/);
});

test('a failed catalog update keeps its reason beside the button', async () => {
  screen();
  const card = createBucketsSection({
    status: async () => MAIN,
    update: async () => {
      throw { code: 'IO_ERROR' };
    },
  });
  const part = await mounted(card);
  part('settings-bucket-update').click();
  await flush();
  assert.notEqual(part('settings-buckets-note').textContent, '');
});

test('the text of a catalog update follows its result', () => {
  assert.equal(catalogUpdateText({ changed: true }), 'Downloaded the official main catalog.');
  assert.match(catalogUpdateText({ changed: false }), /already up to date/);
  assert.match(
    catalogUpdateText({ changed: true, newer_release_needs_modn: '0.13.0' }),
    /newer catalog needs Modn v0\.13\.0/,
  );
  assert.match(
    catalogUpdateText({ changed: true, warnings: [{ kind: 'expired', message: 'x' }] }),
    /has expired/,
  );
});

test('a bucket that Modn cannot read shows its reason beside the others', async () => {
  screen();
  const card = createBucketsSection({
    status: async () => ({
      ...MAIN,
      buckets: [
        { name: 'broken', error: 'folder is missing' },
        { name: 'good', title: 'Good Mods', source_kind: 'git' },
      ],
    }),
  });
  const part = await mounted(card);
  assert.match(part('settings-main-version').textContent, /v1/);
  assert.match(part('settings-registered-buckets').textContent, /folder is missing/);
  assert.match(part('settings-registered-buckets').textContent, /Good Mods/);
});

test('a cancelled sign-in does not claim success, and a failed one gives its reason', async () => {
  screen();
  let error = CANCELLED;
  const card = createAccountsSection({
    status: async () => ({ signedIn: false, source: null }),
    login: async () => {
      throw error;
    },
  });
  const part = await mounted(card);
  part('settings-nexus-login').click();
  await flush();
  assert.equal(part('settings-nexus-note').textContent, '');
  error = { code: 'NEXUS_SSO_TIMEOUT' };
  part('settings-nexus-login').click();
  await flush();
  assert.notEqual(part('settings-nexus-note').textContent, '');
});

test('a key from the environment offers no sign-out and no second sign-in', async () => {
  screen();
  const card = createAccountsSection({
    status: async () => ({ signedIn: true, source: 'environment' }),
  });
  const part = await mounted(card);
  assert.equal(part('settings-nexus-logout').hidden, true);
  assert.equal(part('settings-nexus-login').disabled, true);
  assert.match(part('settings-nexus-status').textContent, /MODN_NEXUS_API_KEY/);
});

test('a user who leaves Settings cancels the runs that it started', async () => {
  const { cancelled } = screen();
  const started = [];
  const forever = ({ runId }) => {
    started.push(runId);
    return new Promise(() => {});
  };
  const cards = [
    [createBucketsSection({ status: async () => MAIN, update: forever }), 'settings-bucket-update'],
    [createAccountsSection({ status: async () => ({}), login: forever }), 'settings-nexus-login'],
    [
      createUpdatesSection({
        load: async () => LOADED,
        check: async () => FOUND,
        install: forever,
      }),
      'settings-install-update',
    ],
  ];
  for (const [card, id] of cards) {
    const part = await mounted(card);
    if (id === 'settings-install-update') {
      part('settings-check-update').click();
      await flush();
    }
    part(id).click();
    await flush();
    card.destroy();
    await flush();
  }
  assert.equal(started.length, cards.length);
  assert.deepEqual(cancelled, started);
});

test('Settings leaves its sections when the view closes', async () => {
  const { document } = screen();
  const root = document.createElement('div');
  document.body.append(root);
  const controller = new AbortController();
  await settings.render(root, {}, controller.signal);
  await root.children[0].ready;
  controller.abort();
  const dark = findByTestId(root, 'settings-appearance-dark');
  const before = dark.checked;
  applyAppearance(before ? 'light' : 'dark');
  assert.equal(dark.checked, before, 'a closed section no longer follows the appearance');
  applyAppearance('dark');
  offerUpdate(FOUND);
  const received = [];
  receiveUpdateOffers((update) => received.push(update))();
  assert.deepEqual(received, [FOUND], 'a closed section takes no offer');
});

test('Settings is on the screen before its slow sections answer', async () => {
  const document = installDom();
  document.documentElement = { dataset: {} };
  installWindow({ invoke: () => new Promise(() => {}) });
  const root = document.createElement('div');
  await settings.render(root, {}, new AbortController().signal);
  assert.ok(findByTestId(root, 'settings-storage'));
});

test('the appearance choice stays enabled, saves the newest value, and follows the Theme panel', async () => {
  const { document } = screen();
  applyAppearance('dark');
  const saves = [];
  const card = createAppearanceSection({
    set: (mode) => {
      const save = deferred();
      saves.push([mode, save]);
      return save.promise;
    },
  });
  const part = await mounted(card);
  const choose = (value) => {
    const input = part(`settings-appearance-${value}`);
    input.checked = true;
    fire(input, 'change');
  };
  choose('light');
  assert.equal(part('settings-appearance-light').disabled, false);
  choose('dark');
  choose('system');
  assert.equal(saves.length, 1);
  saves[0][1].resolve({});
  await flush();
  assert.deepEqual(saves.map(([mode]) => mode), ['light', 'system']);
  assert.equal(part('settings-appearance-system').checked, true);
  saves[1][1].resolve({});
  await flush();
  assert.equal(part('settings-appearance-system').checked, true);
  assert.equal(document.documentElement.dataset.theme, 'light');

  applyAppearance('dark');
  assert.equal(part('settings-appearance-dark').checked, true);
  assert.equal(part('settings-appearance-light').checked, false);
});

test('the update channel stays enabled while it saves, and the newest choice wins', async () => {
  screen();
  const saves = [];
  const card = createUpdatesSection({
    load: async () => LOADED,
    save: (next) => {
      const save = deferred();
      saves.push([next, save]);
      return save.promise;
    },
  });
  const part = await mounted(card);
  const choose = (value) => {
    const input = part(`settings-channel-${value}`);
    input.checked = true;
    fire(input, 'change');
  };
  choose('nightly');
  assert.equal(part('settings-channel-nightly').disabled, false);
  choose('stable');
  saves[0][1].resolve({ ...LOADED, channel: 'nightly' });
  await flush();
  assert.equal(part('settings-channel-stable').checked, true);
  assert.equal(saves[1][0].channel, 'stable');
  saves[1][1].resolve(LOADED);
  await flush();
  assert.equal(part('settings-channel-stable').checked, true);
  assert.match(part('settings-updates-note').textContent, /saved/);
});

test('an app update asks for the version on the screen and shows a newer one instead', async () => {
  screen();
  const asked = [];
  const card = createUpdatesSection({
    load: async () => LOADED,
    check: async () => FOUND,
    install: async (request) => {
      asked.push(request);
      return { ...FOUND, version: '0.12.1' };
    },
  });
  const part = await mounted(card);
  part('settings-check-update').click();
  await flush();
  part('settings-install-update').click();
  await flush();
  assert.equal(asked[0].version, '0.12.0');
  assert.match(part('settings-updates-result').textContent, /0\.12\.1 is available/);
  assert.equal(part('settings-install-update').disabled, false);
});

test('an app update locks the other update controls until it ends', async () => {
  screen();
  const run = deferred();
  const card = createUpdatesSection({
    load: async () => LOADED,
    check: async () => FOUND,
    install: () => run.promise,
  });
  const part = await mounted(card);
  assert.equal(part('settings-updates-result').getAttribute('role'), 'status');
  part('settings-check-update').click();
  await flush();
  part('settings-install-update').click();
  await flush();
  assert.equal(part('settings-check-update').disabled, true);
  assert.equal(part('settings-channel-nightly').disabled, true);
  assert.match(part('settings-install-update').textContent, /Cancel/);
  run.reject(CANCELLED);
  await flush();
  assert.equal(part('settings-check-update').disabled, false);
  assert.match(part('settings-updates-result').textContent, /0\.12\.0 is available/);
});

test('a startup setting that Modn cannot read shows as off', async () => {
  screen();
  const card = createUpdatesSection({ load: async () => ({ version: '0.11.0' }) });
  const part = await mounted(card);
  assert.equal(part('settings-check-on-startup').checked, false);
});

test('a cancelled first catalog download leaves the offer on Home', async () => {
  const document = installDom();
  let reads = 0;
  installWindow({
    invoke: async (command) => {
      if (command === 'bucket_status') {
        reads += 1;
        return { present: false, name: 'main', buckets: [] };
      }
      if (command === 'update_main_bucket') {
        throw CANCELLED;
      }
      return { list_games: [], detect_games: { installations: [] } }[command] ?? {};
    },
  });
  const root = document.createElement('div');
  document.body.append(root);
  await home.render(root, {}, new AbortController().signal);
  findByTestId(root, 'home-fetch-main').click();
  await flush();
  assert.equal(reads, 1);
  assert.doesNotMatch(root.textContent, /Downloaded/);
  assert.equal(findByTestId(root, 'home-fetch-main').disabled, false);
});

test('one section receives an offered update once', () => {
  const first = [];
  const stop = receiveUpdateOffers((update) => first.push(update));
  offerUpdate(FOUND);
  stop();
  offerUpdate({ ...FOUND, version: '0.13.0' });
  const second = [];
  receiveUpdateOffers((update) => second.push(update.version))();
  receiveUpdateOffers((update) => second.push(update.version))();
  assert.deepEqual(first, [FOUND]);
  assert.deepEqual(second, ['0.13.0']);
});

test('an update that Settings did not receive is gone when the page closes', async () => {
  screen();
  const card = createUpdatesSection({ load: () => new Promise(() => {}) });
  offerUpdate(FOUND);
  card.destroy();
  const received = [];
  receiveUpdateOffers((update) => received.push(update))();
  assert.deepEqual(received, [], 'a later visit starts no update by itself');
});

test('a removal that stops early shows the new size of the cache', async () => {
  screen();
  const sizes = [
    { bytes: 2048, count: 2, unusedBytes: 2048, unusedCount: 2 },
    { bytes: 1024, count: 1, unusedBytes: 1024, unusedCount: 1 },
  ];
  const storage = await mounted(
    createStorageSection({
      status: async () => sizes.shift(),
      prune: async () => {
        throw { code: 'BACKEND_FAILED' };
      },
    }),
  );
  storage('settings-cache-prune').click();
  await flush();
  assert.match(storage('settings-cache-size').textContent, /1\.0 KiB \(1 archive\)/);
  assert.notEqual(storage('settings-cache-note').textContent, '');
  assert.equal(storage('settings-cache-prune').disabled, false);
});

test('each section announces its notes', async () => {
  screen();
  const storage = await mounted(createStorageSection({ status: async () => ({}) }));
  const updates = await mounted(createUpdatesSection({ load: async () => LOADED }));
  assert.equal(storage('settings-cache-note').getAttribute('role'), 'status');
  assert.equal(updates('settings-updates-note').getAttribute('role'), 'status');
});

test('a user who leaves Home cancels the first catalog download', async () => {
  const document = installDom();
  const cancelled = [];
  let started = null;
  installWindow({
    invoke: async (command, args) => {
      if (command === 'update_main_bucket') {
        started = args.runId;
        return new Promise(() => {});
      }
      if (command === 'cancel_run') {
        cancelled.push(args.runId);
      }
      return {
        bucket_status: { present: false, name: 'main', buckets: [] },
        list_games: [],
        detect_games: { installations: [] },
      }[command] ?? {};
    },
  });
  const root = document.createElement('div');
  document.body.append(root);
  const view = new AbortController();
  await home.render(root, {}, view.signal);
  findByTestId(root, 'home-fetch-main').click();
  await flush();
  view.abort();
  await flush();
  assert.ok(started);
  assert.deepEqual(cancelled, [started]);
});
