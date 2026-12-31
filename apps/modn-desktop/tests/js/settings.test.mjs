import assert from 'node:assert/strict';
import test from 'node:test';

import * as home from '../../ui/js/home.js';
import { parseRoute } from '../../ui/js/route.js';
import * as settings from '../../ui/js/settings.js';
import { createAccountsSection } from '../../ui/js/settings/accounts.js';
import { createAppearanceSection } from '../../ui/js/settings/appearance.js';
import { createBucketsSection } from '../../ui/js/settings/buckets.js';
import { createStorageSection, formatBytes } from '../../ui/js/settings/storage.js';
import { createUpdatesSection } from '../../ui/js/settings/updates.js';
import { findByTestId, fire, flush, installDom, installWindow } from './support/fake-dom.mjs';

test('parseRoute recognizes the settings screen', () => {
  assert.deepEqual(parseRoute('#/settings'), { view: 'settings', path: '' });
  assert.deepEqual(parseRoute('#/'), { view: 'home', path: '' });
});

test('buckets section shows main version, update time, registered buckets, and runs update', async () => {
  installDom();
  let updated = 0;
  let version = 'v2026.12.16';
  const card = createBucketsSection({
    status: async () => ({
      present: true,
      name: 'main',
      release: version,
      sequence: 4,
      updated_at: '2026-12-30T11:00:00Z',
      buckets: [{ name: 'community', title: 'Community Mods', source_kind: 'git' }],
    }),
    update: async () => {
      updated += 1;
      version = 'v2026.12.30';
      return { changed: true };
    },
  });
  document.body.append(card);
  await card.ready;

  assert.match(findByTestId(card, 'settings-main-version').textContent, /v2026\.12\.16/);
  assert.match(findByTestId(card, 'settings-main-version').textContent, /#4/);
  assert.match(findByTestId(card, 'settings-main-updated').textContent, /Last updated:/);
  assert.equal(findByTestId(card, 'settings-registered-buckets').hidden, false);
  assert.match(findByTestId(card, 'settings-registered-buckets').textContent, /Community Mods/);

  installWindow();
  findByTestId(card, 'settings-bucket-update').click();
  await flush();
  await flush();
  assert.equal(updated, 1);
  assert.match(findByTestId(card, 'settings-main-version').textContent, /v2026\.12\.30/);
  card.destroy();
});

test('accounts section shows Nexus status, signs in via SSO, signs out, and exposes no key', async () => {
  installDom();
  installWindow();
  let auth = { signedIn: false, source: null };
  let logins = 0;
  let clears = 0;
  const card = createAccountsSection({
    status: async () => auth,
    login: async () => {
      logins += 1;
      auth = { signedIn: true, source: 'credential_store' };
      return auth;
    },
    clear: async () => {
      clears += 1;
      auth = { signedIn: false, source: null };
      return auth;
    },
  });
  document.body.append(card);
  await card.ready;

  assert.match(findByTestId(card, 'settings-nexus-status').textContent, /Not signed in/);
  assert.equal(findByTestId(card, 'settings-nexus-logout').hidden, true);

  findByTestId(card, 'settings-nexus-login').click();
  await flush();
  await flush();
  assert.equal(logins, 1);
  assert.match(findByTestId(card, 'settings-nexus-status').textContent, /credential store of your system/);
  assert.equal(findByTestId(card, 'settings-nexus-logout').hidden, false);

  findByTestId(card, 'settings-nexus-logout').click();
  await flush();
  assert.equal(clears, 1);
  assert.match(findByTestId(card, 'settings-nexus-status').textContent, /Not signed in/);
  assert.equal(findByTestId(card, 'settings-nexus-logout').hidden, true);
  card.destroy();
});

test('storage section formats sizes, warns about undo, and prunes unused archives', async () => {
  installDom();
  assert.equal(formatBytes(512), '512 B');
  assert.equal(formatBytes(2048), '2.0 KiB');
  assert.equal(formatBytes(5 * 1024 * 1024), '5.0 MiB');

  let state = {
    bytes: 3 * 1024 * 1024,
    count: 3,
    unusedBytes: 2 * 1024 * 1024,
    unusedCount: 2,
    localBytes: 1536 * 1024,
    localCount: 1,
  };
  let confirm = false;
  const card = createStorageSection({
    status: async () => state,
    prune: async () => {
      if (!confirm) {
        return { confirmed: false };
      }
      state = { bytes: 1024 * 1024, count: 1, unusedBytes: 0, unusedCount: 0 };
      return { confirmed: true, removedCount: 2, removedBytes: 2 * 1024 * 1024 };
    },
  });
  await card.ready;

  assert.match(card.textContent, /undo may need a new download/i);
  assert.match(findByTestId(card, 'settings-cache-size').textContent, /3\.0 MiB/);
  assert.match(findByTestId(card, 'settings-cache-unused').textContent, /2\.0 MiB/);
  assert.match(
    findByTestId(card, 'settings-cache-local').textContent,
    /installed from a file: 1\.5 MiB \(1 archive\)/,
  );
  const pruneBtn = findByTestId(card, 'settings-cache-prune');
  assert.equal(pruneBtn.disabled, false);

  pruneBtn.click();
  await flush();
  assert.equal(pruneBtn.disabled, false, 'declining confirmation leaves unused archives intact');

  confirm = true;
  pruneBtn.click();
  await flush();
  await flush();
  assert.match(findByTestId(card, 'settings-cache-note').textContent, /Removed 2 archives/);
  assert.equal(findByTestId(card, 'settings-cache-local').textContent, '');
  assert.equal(pruneBtn.disabled, true);
});

test('appearance section updates the saved appearance and reverts on failure', async () => {
  const document = installDom();
  document.documentElement = { dataset: {} };
  const { window } = installWindow();
  window.__MODN_APPEARANCE__ = 'dark';
  const saved = [];
  let fail = false;
  const card = createAppearanceSection({
    set: async (mode) => {
      if (fail) {
        throw { code: 'IO_ERROR' };
      }
      saved.push(mode);
      return { appearance: mode };
    },
  });

  const light = findByTestId(card, 'settings-appearance-light');
  light.checked = true;
  fire(light, 'change');
  await flush();
  assert.deepEqual(saved, ['light']);
  assert.equal(document.documentElement.dataset.theme, 'light');

  fail = true;
  const dark = findByTestId(card, 'settings-appearance-dark');
  dark.checked = true;
  fire(dark, 'change');
  await flush();
  assert.equal(light.checked, true);
  assert.notEqual(findByTestId(card, 'settings-appearance-note').textContent, '');
  card.destroy();
});

test('updates section loads version and channel, saves changes, and reverts on error', async () => {
  installDom();
  const saved = [];
  let fail = false;
  const card = createUpdatesSection({
    load: async () => ({ version: '0.11.0', channel: 'stable', checkOnStartup: true }),
    save: async (next) => {
      if (fail) {
        throw { code: 'IO_ERROR' };
      }
      saved.push(next);
      return { version: '0.11.0', ...next };
    },
  });
  await card.ready;

  assert.match(findByTestId(card, 'settings-updates-version').textContent, /v0\.11\.0/);
  const stable = findByTestId(card, 'settings-channel-stable');
  const nightly = findByTestId(card, 'settings-channel-nightly');
  const startup = findByTestId(card, 'settings-check-on-startup');
  assert.equal(stable.checked, true);
  assert.equal(startup.checked, true);

  nightly.checked = true;
  stable.checked = false;
  fire(nightly, 'change');
  await flush();
  assert.deepEqual(saved, [{ channel: 'nightly', checkOnStartup: true }]);

  startup.checked = false;
  fire(startup, 'change');
  await flush();
  assert.deepEqual(saved[1], { channel: 'nightly', checkOnStartup: false });

  fail = true;
  startup.checked = true;
  fire(startup, 'change');
  await flush();
  assert.equal(startup.checked, false, 'failed save restores previous toggle state');
});

test('updates section checks for updates and shows available, current, and unavailable states', async () => {
  installDom();
  let reply = {
    status: 'available',
    version: '0.12.0',
    notes: 'Fresh fixes and updates.',
    channel: 'stable',
  };
  const card = createUpdatesSection({
    load: async () => ({ version: '0.11.0', channel: 'stable', checkOnStartup: true }),
    save: async () => ({ version: '0.11.0', channel: 'stable', checkOnStartup: true }),
    check: async () => reply,
    install: async () => ({}),
  });
  await card.ready;

  const checkButton = findByTestId(card, 'settings-check-update');
  const installButton = findByTestId(card, 'settings-install-update');
  const result = findByTestId(card, 'settings-updates-result');
  const notes = findByTestId(card, 'settings-updates-notes');
  assert.equal(installButton.parentNode.parentNode.hidden, true);

  checkButton.click();
  await flush();
  assert.match(result.textContent, /0\.12\.0/);
  assert.equal(notes.textContent, 'Fresh fixes and updates.');
  assert.equal(notes.hidden, false);
  assert.equal(installButton.parentNode.parentNode.hidden, false);

  reply = { status: 'up_to_date', version: '0.11.0', channel: 'stable' };
  checkButton.click();
  await flush();
  assert.match(result.textContent, /up to date/i);
  assert.equal(installButton.parentNode.parentNode.hidden, true);

  reply = { status: 'unavailable', reason: 'dev_or_portable', channel: 'stable' };
  checkButton.click();
  await flush();
  assert.match(result.textContent, /development or portable builds/);
  assert.equal(installButton.parentNode.parentNode.hidden, true);

  reply = { status: 'unavailable', reason: 'unsigned_build', channel: 'nightly' };
  checkButton.click();
  await flush();
  assert.match(result.textContent, /unsigned builds/);
  assert.equal(installButton.parentNode.parentNode.hidden, true);
});

test('updates section installs an available update and reports UPDATE_BUSY', async () => {
  installDom();
  installWindow();
  let installs = 0;
  let fail = false;
  const card = createUpdatesSection({
    load: async () => ({ version: '0.11.0', channel: 'stable', checkOnStartup: true }),
    save: async () => ({ version: '0.11.0', channel: 'stable', checkOnStartup: true }),
    check: async () => ({
      status: 'available',
      version: '0.12.0',
      notes: '',
      channel: 'stable',
    }),
    install: async () => {
      installs += 1;
      if (fail) {
        throw { code: 'UPDATE_BUSY' };
      }
      return {};
    },
  });
  await card.ready;

  findByTestId(card, 'settings-check-update').click();
  await flush();
  findByTestId(card, 'settings-install-update').click();
  await flush();
  assert.equal(installs, 1);
  assert.match(findByTestId(card, 'settings-updates-result').textContent, /Installing Modn v0\.12\.0/);

  findByTestId(card, 'settings-check-update').click();
  await flush();
  fail = true;
  findByTestId(card, 'settings-install-update').click();
  await flush();
  assert.equal(installs, 2);
  assert.match(findByTestId(card, 'settings-updates-note').textContent, /busy/i);
  assert.match(findByTestId(card, 'settings-updates-result').textContent, /0\.12\.0 is available/);
});

test('changing the update channel clears a stale update check result', async () => {
  installDom();
  const card = createUpdatesSection({
    load: async () => ({ version: '0.11.0', channel: 'stable', checkOnStartup: true }),
    save: async ({ channel, checkOnStartup }) => ({
      version: '0.11.0',
      channel,
      checkOnStartup,
    }),
    check: async () => ({
      status: 'available',
      version: '0.12.0',
      notes: 'Available notes',
      channel: 'stable',
    }),
    install: async () => ({}),
  });
  await card.ready;

  findByTestId(card, 'settings-check-update').click();
  await flush();
  assert.equal(findByTestId(card, 'settings-install-update').parentNode.parentNode.hidden, false);

  const nightly = findByTestId(card, 'settings-channel-nightly');
  nightly.checked = true;
  fire(nightly, 'change');
  await flush();
  assert.equal(findByTestId(card, 'settings-updates-result').textContent, '');
  assert.equal(findByTestId(card, 'settings-install-update').parentNode.parentNode.hidden, true);
  assert.equal(findByTestId(card, 'settings-updates-notes').hidden, true);
});

test('settings view mounts all seven sections', async () => {
  const document = installDom();
  installWindow({
    invoke: async (command) => {
      const answers = {
        bucket_status: { present: true, name: 'main', release: 'v2026.12.16', buckets: [] },
        nexus_auth_status: { signedIn: false, source: null },
        cache_status: { bytes: 0, count: 0, unusedBytes: 0, unusedCount: 0 },
        auto_images: { enabled: true },
        nxm_handler_status: { handler: 'unset' },
        update_settings: { version: '0.11.0', channel: 'stable', checkOnStartup: true },
      };
      return answers[command] ?? {};
    },
  });
  const root = document.createElement('div');
  document.body.append(root);
  const controller = new AbortController();
  await settings.render(root, { view: 'settings' }, controller.signal);

  for (const id of [
    'settings-buckets',
    'settings-accounts',
    'settings-storage',
    'settings-appearance',
    'image-setting',
    'nxm-setting',
    'settings-updates',
  ]) {
    assert.ok(findByTestId(root, id), `settings screen must render ${id}`);
  }
  controller.abort();
});

test('home offers to download main when bucketStatus reports main is missing', async () => {
  const document = installDom();
  let present = false;
  let updates = 0;
  installWindow({
    invoke: async (command) => {
      if (command === 'bucket_status') {
        return { present, name: 'main', buckets: [] };
      }
      if (command === 'update_main_bucket') {
        updates += 1;
        present = true;
        return { changed: true };
      }
      if (command === 'list_games') {
        return [];
      }
      if (command === 'detect_games') {
        return { installations: [] };
      }
      return {};
    },
  });
  const root = document.createElement('div');
  document.body.append(root);
  const controller = new AbortController();
  await home.render(root, { view: 'home' }, controller.signal);

  assert.ok(findByTestId(root, 'home-missing-main'), 'missing main must show download offer');
  findByTestId(root, 'home-fetch-main').click();
  await flush();
  await flush();
  assert.equal(updates, 1);
  assert.equal(findByTestId(root, 'home-missing-main'), null, 'banner disappears once main is present');
  controller.abort();
});
