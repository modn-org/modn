import assert from 'node:assert/strict';
import test from 'node:test';

import * as api from '../../ui/js/api.js';
import * as nxm from '../../ui/js/api/nxm.js';
import * as onboarding from '../../ui/js/api/onboarding.js';
import { installWindow } from './support/fake-dom.mjs';

const ALLOWED = new Set(['cli_query', 'cli_write', 'theme', 'nxm', 'host']);

test('every webview API wrapper invokes one of the five domain commands', async () => {
  const calls = [];
  installWindow({
    raw: true,
    invoke: async (command, args) => {
      calls.push({ command, args });
      return {};
    },
  });

  await api.listGames();
  await api.installMod({
    gameId: 'balatro',
    path: 'C:/game',
    modId: 'lovely',
    allowNativeInjector: true,
    allowExecutables: ['tools/helper.exe'],
    runId: 'run-1',
  });
  await api.selectTheme('balatro', 'neon', 'dark');
  await nxm.resolveNxm({ handle: 'h-1' });
  await api.copyDiagnostics();
  await onboarding.installFomod({
    gameId: 'balatro',
    path: 'C:/game',
    archive: 'C:/mod.zip',
    selections: { steps: {} },
    runId: 'run-2',
  });

  for (const call of calls) {
    assert.ok(ALLOWED.has(call.command), `unexpected IPC command: ${call.command}`);
    assert.equal(typeof call.args.request.op, 'string');
  }
  assert.deepEqual(calls[0], { command: 'cli_query', args: { request: { op: 'list_games' } } });
  assert.deepEqual(calls[1], {
    command: 'cli_write',
    args: {
      runId: 'run-1',
      request: {
        op: 'install_mod',
        installation: { gameId: 'balatro', path: 'C:/game' },
        modId: 'lovely',
        approvals: { allowNativeInjector: true, allowExecutables: ['tools/helper.exe'] },
        nxm: null,
      },
    },
  });
  assert.deepEqual(calls[2], {
    command: 'theme',
    args: { request: { op: 'select', game: 'balatro', theme: 'neon', variant: 'dark' } },
  });
  assert.deepEqual(calls[3], {
    command: 'nxm',
    args: { request: { op: 'resolve', handle: 'h-1' } },
  });
  assert.deepEqual(calls[4], {
    command: 'host',
    args: { request: { op: 'copy_diagnostics' } },
  });
  assert.deepEqual(calls[5], {
    command: 'cli_write',
    args: {
      runId: 'run-2',
      request: {
        op: 'install_fomod',
        installation: { gameId: 'balatro', path: 'C:/game' },
        archive: 'C:/mod.zip',
        selections: { steps: {} },
      },
    },
  });
});
