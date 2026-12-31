import assert from 'node:assert/strict';
import { readFileSync, writeFileSync } from 'node:fs';
import test from 'node:test';

import * as api from '../../ui/js/api.js';
import { installWindow } from './support/fake-dom.mjs';

const ALLOWED = new Set(['cli_query', 'cli_write', 'theme', 'nxm', 'host']);
const INSTALL = { gameId: 'balatro', path: 'C:/game' };

const REQUESTS = new URL('./support/webview-requests.json', import.meta.url);
const WRAPPER_CONTRACTS = [
  ['listGames', () => api.listGames(), 'cli_query', 'list_games'],
  ['listInstallations', () => api.listInstallations({ gameId: 'balatro' }), 'cli_query', 'list_installations'],
  ['detectGames', () => api.detectGames(), 'cli_query', 'detect_games'],
  ['activateGame', () => api.activateGame(INSTALL), 'cli_query', 'activate_game'],
  ['addGame', () => api.addGame({ gameId: 'balatro' }), 'host', 'add_game'],
  ['removeGame', () => api.removeGame(INSTALL), 'host', 'remove_game'],
  ['play', () => api.play(INSTALL), 'cli_query', 'play'],
  ['listPackages', () => api.listPackages(INSTALL), 'cli_query', 'list_packages'],
  ['catalog', () => api.catalog({ ...INSTALL, query: 'lovely' }), 'cli_query', 'catalog'],
  ['planInstall', () => api.planInstall({ ...INSTALL, modId: 'lovely' }), 'cli_query', 'plan_install'],
  ['loadMedia', () => api.loadMedia({ gameId: 'balatro', bucket: 'main', modId: 'lovely' }), 'cli_query', 'load_media'],
  ['loadThumbnails', () => api.loadThumbnails({ gameId: 'balatro', mods: [{ bucket: 'main', modId: 'lovely' }], batchId: 'b1' }), 'cli_query', 'load_thumbnails'],
  ['loadCollectionImage', () => api.loadCollectionImage({ gameId: 'balatro', bucket: 'main', collection: 'starter', batchId: 'b' }), 'cli_query', 'load_collection_image'],
  ['importPack', () => api.importPack({ ...INSTALL, pack: 'C:/p.json', allowNativeInjector: false, runId: 'r1' }), 'cli_write', 'import_pack'],
  ['installArchive', () => api.installArchive({ ...INSTALL, archive: 'C:/m.zip', allowNativeInjector: false, runId: 'r2' }), 'cli_write', 'install_archive'],
  ['uninstall', () => api.uninstall({ ...INSTALL, packageId: 'pkg-1', runId: 'r3' }), 'cli_write', 'uninstall'],
  ['installMod', () => api.installMod({ ...INSTALL, modId: 'lovely', allowNativeInjector: true, allowExecutables: ['tools/helper.exe'], runId: 'r4' }), 'cli_write', 'install_mod'],
  ['setPin', () => api.setPin({ ...INSTALL, packageId: 'pkg-1', pinned: true }), 'cli_query', 'set_pin'],
  ['recover', () => api.recover({ gameId: 'balatro' }), 'cli_query', 'recover'],
  ['update', () => api.update({ ...INSTALL, packageId: 'pkg-1', allowNativeInjector: false, runId: 'r5' }), 'cli_write', 'update'],
  ['history', () => api.history({ gameId: 'balatro' }), 'cli_query', 'history'],
  ['undo', () => api.undo({ operationId: 'op-1', runId: 'r6' }), 'cli_write', 'undo'],
  ['fomodInstaller', () => api.fomodInstaller({ archive: 'C:/m.zip' }), 'cli_query', 'fomod_installer'],
  ['installFomod', () => api.installFomod({ ...INSTALL, archive: 'C:/m.zip', selections: { steps: {} }, runId: 'r7' }), 'cli_write', 'install_fomod'],
  ['adoptCatalog', () => api.adoptCatalog({ ...INSTALL, modId: 'lovely', runId: 'r8' }), 'cli_write', 'adopt_catalog'],
  ['installNxmDirect', () => api.installNxmDirect({ ...INSTALL, nxm: 'nxm-1', allowNativeInjector: true, allowExecutables: ['tools/helper.exe'], runId: 'r10' }), 'cli_write', 'install_nxm_direct'],
  ['planNxmDirect', () => api.planNxmDirect({ handle: 'nxm-1', ...INSTALL }), 'nxm', 'plan_direct'],
  ['collectionSuggestion', () => api.collectionSuggestion(INSTALL), 'cli_query', 'collection_suggestion'],
  ['featuredCollection', () => api.featuredCollection({ gameId: 'balatro' }), 'cli_query', 'featured_collection'],
  ['listCollections', () => api.listCollections({ gameId: 'balatro' }), 'cli_query', 'list_collections'],
  ['declineCollection', () => api.declineCollection({ gameId: 'balatro', bucket: 'main', collection: 'starter' }), 'cli_query', 'decline_collection'],
  ['installCollection', () => api.installCollection({ ...INSTALL, bucket: 'main', collection: 'starter', skip: [], allowNativeInjector: false, runId: 'r9' }), 'cli_write', 'install_collection'],
  ['browse', () => api.browse({ ...INSTALL, text: 'ui', tags: ['qol'], state: 'installed', sort: 'name', page: 1, pageSize: 30 }), 'cli_query', 'browse'],
  ['listProfiles', () => api.listProfiles(INSTALL), 'cli_query', 'list_profiles'],
  ['createProfile', () => api.createProfile({ ...INSTALL, name: 'spare', copyOf: 'default' }), 'cli_query', 'create_profile'],
  ['planProfileSwitch', () => api.planProfileSwitch({ ...INSTALL, name: 'spare' }), 'cli_query', 'plan_profile_switch'],
  ['switchProfile', () => api.switchProfile({ ...INSTALL, name: 'spare', runId: 'r11' }), 'cli_write', 'switch_profile'],
  ['deleteProfile', () => api.deleteProfile({ ...INSTALL, name: 'spare' }), 'host', 'delete_profile'],
  ['enableMod', () => api.enableMod({ ...INSTALL, packageId: 'pkg-1' }), 'cli_query', 'enable_mod'],
  ['disableMod', () => api.disableMod({ ...INSTALL, packageId: 'pkg-1', name: 'Alpha' }), 'host', 'disable_mod'],
  ['repairMod', () => api.repairMod({ ...INSTALL, packageId: 'pkg-1', name: 'Alpha' }), 'host', 'repair_mod'],
  ['planProfileOrder', () => api.planProfileOrder({ ...INSTALL, name: 'default', packages: ['pkg-1'] }), 'cli_query', 'plan_profile_order'],
  ['setProfileOrder', () => api.setProfileOrder({ ...INSTALL, name: 'default', packages: ['pkg-1'] }), 'cli_query', 'set_profile_order'],
  ['listConflicts', () => api.listConflicts(INSTALL), 'cli_query', 'list_conflicts'],
  ['applyProfile', () => api.applyProfile({ ...INSTALL, name: 'default' }), 'cli_query', 'apply_profile'],
  ['pickArchive', () => api.pickArchive(), 'host', 'pick_archive'],
  ['pickPack', () => api.pickPack(), 'host', 'pick_pack'],
  ['diagnostics', () => api.diagnostics(), 'cli_query', 'diagnostics'],
  ['copyDiagnostics', () => api.copyDiagnostics(INSTALL), 'host', 'copy_diagnostics'],
  ['checkHealth', () => api.checkHealth(INSTALL), 'cli_query', 'check_health'],
  ['onlineSource', () => api.onlineSource({ gameId: 'valheim' }), 'cli_query', 'online_source'],
  ['searchOnline', () => api.searchOnline({ gameId: 'valheim', text: 'boats', categories: ['17'], sort: 'updated', page: 1, deprecated: false, adult: false }), 'cli_query', 'search_online'],
  ['onlineCategories', () => api.onlineCategories({ gameId: 'valheim' }), 'cli_query', 'online_categories'],
  ['onlineMod', () => api.onlineMod({ gameId: 'valheim', package: 'Team/Boats' }), 'cli_query', 'online_mod'],
  ['loadOnlineImages', () => api.loadOnlineImages({ gameId: 'valheim', urls: ['https://example.com/a.png'], batchId: 'b' }), 'cli_query', 'load_online_images'],
  ['reviewOnline', () => api.reviewOnline({ ...INSTALL, package: 'Team/Boats', change: 'install', runId: 'r12' }), 'cli_write', 'review_online'],
  ['changeOnline', () => api.changeOnline({ ...INSTALL, package: 'Team/Boats', change: 'update', review: 'a1', allowNativeInjector: true, allowExecutables: ['tools/helper.exe'], runId: 'r13' }), 'cli_write', 'change_online'],
  ['openLogFolder', () => api.openLogFolder(), 'host', 'open_log_folder'],
  ['openLink', () => api.openLink({ url: 'https://example.com' }), 'host', 'open_link'],
  ['autoImages', () => api.autoImages(), 'host', 'auto_images'],
  ['setAutoImages', () => api.setAutoImages({ enabled: false }), 'host', 'set_auto_images'],
  ['cancelThumbnails', () => api.cancelThumbnails({ batchId: 'b1' }), 'host', 'cancel_thumbnails'],
  ['setAppearance', () => api.setAppearance('dark'), 'host', 'set_appearance'],
  ['cancelRun', () => api.cancelRun({ runId: 'r1' }), 'host', 'cancel_run'],
  ['listThemes', () => api.listThemes('balatro'), 'theme', 'list'],
  ['resolveTheme', () => api.resolveTheme('balatro'), 'theme', 'resolve'],
  ['selectTheme', () => api.selectTheme('balatro', 'neon', 'dark'), 'theme', 'select'],
  ['selectNoTheme', () => api.selectNoTheme('balatro'), 'theme', 'select'],
  ['resetTheme', () => api.resetTheme('balatro'), 'theme', 'reset'],
  ['importTheme', () => api.importTheme(), 'theme', 'import'],
  ['takeNxmLinks', () => api.takeNxmLinks(), 'nxm', 'take_links'],
  ['resolveNxm', () => api.resolveNxm({ handle: 'h-1' }), 'nxm', 'resolve'],
  ['dismissNxm', () => api.dismissNxm({ handle: 'h-1' }), 'nxm', 'dismiss'],
  ['nxmHandlerStatus', () => api.nxmHandlerStatus(), 'nxm', 'handler_status'],
  ['setNxmHandler', () => api.setNxmHandler({ register: true }), 'nxm', 'set_handler'],
  ['bucketStatus', () => api.bucketStatus(), 'cli_query', 'bucket_status'],
  ['updateMainBucket', () => api.updateMainBucket({ runId: 'r11' }), 'cli_write', 'update_main_bucket'],
  ['cacheStatus', () => api.cacheStatus(), 'cli_query', 'cache_status'],
  ['pruneCache', () => api.pruneCache(), 'host', 'prune_cache'],
  ['nexusAuthStatus', () => api.nexusAuthStatus(), 'cli_query', 'nexus_auth_status'],
  ['nexusAuthLogin', () => api.nexusAuthLogin({ runId: 'r12' }), 'cli_write', 'nexus_auth_login'],
  ['nexusAuthClear', () => api.nexusAuthClear(), 'cli_query', 'nexus_auth_clear'],
  ['updateSettings', () => api.updateSettings(), 'host', 'update_settings'],
  ['setUpdateSettings', () => api.setUpdateSettings({ channel: 'nightly', checkOnStartup: false }), 'host', 'set_update_settings'],
  ['checkForUpdate', () => api.checkForUpdate(), 'host', 'check_for_update'],
  ['installUpdate', () => api.installUpdate({ version: '0.12.0', runId: 'r13' }), 'cli_write', 'install_update'],
];

test('every webview API wrapper invokes its expected domain command and op', async () => {
  const calls = [];
  installWindow({
    raw: true,
    invoke: async (command, args) => {
      calls.push({ command, args });
      return {};
    },
  });

  for (const [name, invokeWrapper, expectedCommand, expectedOp] of WRAPPER_CONTRACTS) {
    const start = calls.length;
    await invokeWrapper();
    assert.equal(calls.length, start + 1, `${name} must invoke once`);
    const call = calls[start];
    assert.ok(ALLOWED.has(call.command), `${name} used unexpected IPC command: ${call.command}`);
    assert.equal(call.command, expectedCommand, `${name} command mismatch`);
    assert.equal(call.args.request.op, expectedOp, `${name} op mismatch`);
  }
  const requests = calls.map(({ command, args }) => ({ command, request: args.request }));
  if (process.env.MODN_UPDATE_REQUESTS) {
    const lines = requests.map((request) => `  ${JSON.stringify(request)}`);
    writeFileSync(REQUESTS, `[\n${lines.join(',\n')}\n]\n`);
  }
  assert.deepEqual(
    JSON.parse(readFileSync(REQUESTS, 'utf8')),
    JSON.parse(JSON.stringify(requests)),
    'run this test with MODN_UPDATE_REQUESTS=1, then run the Rust test that reads the file',
  );

  const byOp = new Map(calls.map((call) => [call.args.request.op, call]));
  assert.deepEqual(byOp.get('list_games'), {
    command: 'cli_query',
    args: { request: { op: 'list_games' } },
  });
  assert.deepEqual(byOp.get('install_mod'), {
    command: 'cli_write',
    args: {
      runId: 'r4',
      request: {
        op: 'install_mod',
        installation: { gameId: 'balatro', path: 'C:/game' },
        modId: 'lovely',
        approvals: { allowNativeInjector: true, allowExecutables: ['tools/helper.exe'] },
        nxm: null,
      },
    },
  });
  assert.deepEqual(byOp.get('update'), {
    command: 'cli_write',
    args: {
      runId: 'r5',
      request: {
        op: 'update',
        installation: { gameId: 'balatro', path: 'C:/game' },
        packageId: 'pkg-1',
        approvals: { allowNativeInjector: false, allowExecutables: [] },
      },
    },
  });
  assert.deepEqual(byOp.get('select'), {
    command: 'theme',
    args: { request: { op: 'select', game: 'balatro', theme: null, variant: undefined } },
  });
  assert.deepEqual(byOp.get('resolve'), {
    command: 'nxm',
    args: { request: { op: 'resolve', handle: 'h-1' } },
  });
  assert.deepEqual(byOp.get('copy_diagnostics'), {
    command: 'host',
    args: { request: { op: 'copy_diagnostics', installation: INSTALL } },
  });
  assert.deepEqual(byOp.get('install_nxm_direct'), {
    command: 'cli_write',
    args: {
      runId: 'r10',
      request: {
        op: 'install_nxm_direct',
        installation: { gameId: 'balatro', path: 'C:/game' },
        nxm: 'nxm-1',
        approvals: { allowNativeInjector: true, allowExecutables: ['tools/helper.exe'] },
        selections: null,
      },
    },
  });
  assert.deepEqual(byOp.get('plan_direct'), {
    command: 'nxm',
    args: {
      request: {
        op: 'plan_direct',
        handle: 'nxm-1',
        installation: { gameId: 'balatro', path: 'C:/game' },
      },
    },
  });
  assert.deepEqual(byOp.get('install_fomod'), {
    command: 'cli_write',
    args: {
      runId: 'r7',
      request: {
        op: 'install_fomod',
        installation: { gameId: 'balatro', path: 'C:/game' },
        archive: 'C:/m.zip',
        selections: { steps: {} },
      },
    },
  });
});

test('fake window rejects mismatched command/op pairs and invalid runId before flattening', () => {
  installWindow({ invoke: async () => ({}) });

  assert.throws(
    () => window.__TAURI__.core.invoke('cli_query', { request: { op: 'update' } }),
    /Invalid domain call/,
  );
  assert.throws(
    () => window.__TAURI__.core.invoke('cli_write', { request: { op: 'update' } }),
    /requires non-empty runId/,
  );
  assert.throws(
    () =>
      window.__TAURI__.core.invoke('cli_query', {
        runId: 'r1',
        request: { op: 'list_games' },
      }),
    /must not pass runId/,
  );
});
