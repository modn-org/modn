import assert from 'node:assert/strict';
import test from 'node:test';

import { createTile } from '../../ui/js/library/tile.js';
import { libraryModel } from '../../ui/js/library/data.js';
import { messageFor } from '../../ui/js/messages.js';
import { render } from '../../ui/js/online.js';
import {
  deferred,
  findByTestId,
  flush,
  installDom,
  installWindow,
  lastToast,
} from './support/fake-dom.mjs';

const CTX = { gameId: 'demo', path: 'C:/game', package: 'Team/Boats' };
const PATH = '?path=C%3A%2Fgame';

function installed(version, more = {}) {
  return {
    id: 'online-1',
    pinned: false,
    provider: { provider: 'thunderstore', package: 'Team/Boats', version },
    ...more,
  };
}

function change(name, more = {}, plan = {}) {
  return {
    package: `Team/${name}`,
    version: '1.10.0',
    replaced_version: null,
    known_blake3: null,
    plugins: [],
    native_libraries: [],
    plan: {
      operations: [{ source: 'a', destination: `BepInEx/plugins/${name}.dll` }],
      blockers: [],
      overrides: [],
      ...plan,
    },
    ...more,
  };
}

function report(packages = [change('Loader'), change('Boats')], more = {}) {
  return { packages, reviewable: true, review_identity: 'seen', ...more };
}

async function settle() {
  await flush();
  await flush();
}

async function open({ packages = [], entry = {}, answers = {}, ctx = CTX } = {}) {
  const document = installDom();
  const calls = [];
  const state = { packages };
  const replies = {
    online_mod: {
      provider: { id: 'thunderstore', name: 'Thunderstore' },
      entry: {
        package: 'Team/Boats',
        name: 'Boats',
        author: 'Team',
        summary: '',
        version: '1.10.0',
        page_url: 'https://thunderstore.io/c/demo/p/Team/Boats/',
        image_url: null,
        categories: [],
        downloads: null,
        rating: null,
        updated_on: null,
        deprecated: false,
        adult: false,
        catalog: null,
        ...entry,
      },
      description: null,
      versions: [],
      stale_seconds: null,
    },
    list_packages: () => state.packages,
    review_online: report(),
    change_online: { operationId: 'op-1' },
    uninstall: { operationId: 'op-2' },
    undo: {},
    ...answers,
  };
  installWindow({
    invoke: async (command, args) => {
      calls.push({ command, args });
      const reply = replies[command] ?? {};
      return typeof reply === 'function' ? reply(args) : reply;
    },
  });
  const root = document.createElement('div');
  document.body.append(root);
  const controller = new AbortController();
  await render(root, ctx, controller.signal);
  await settle();
  const by = (testId) => findByTestId(document.body, testId);
  return {
    state,
    controller,
    by,
    calls,
    named: (command) => calls.filter((call) => call.command === command),
    text: (testId) => by(testId)?.textContent,
    press: async (testId) => {
      by(testId).click();
      await settle();
    },
  };
}

test('an install shows every mod first and then installs the shown review', async () => {
  const page = await open();
  assert.equal(page.text('online-mod-state'), 'Not installed');
  assert.equal(page.by('online-change').getAttribute('aria-label'), 'Install Boats');
  assert.equal(page.by('online-uninstall'), null);
  await page.press('online-change');
  const [{ args: asked }] = page.named('review_online');
  assert.equal(asked.package, 'Team/Boats');
  assert.equal(asked.change, 'install');
  assert.match(page.text('prompt'), /Install Boats from Thunderstore/);
  assert.match(page.text('prompt'), /does not review the mods of Thunderstore.*all rights of the game/);
  assert.match(page.text('prompt'), /2 mods, 2 files/);
  assert.match(page.text('prompt'), /cannot check a first download/);
  assert.match(page.text('online-review-Team/Loader'), /Team\/Loader 1\.10\.0Install.*Loader\.dll/);
  assert.equal(page.named('change_online').length, 0);

  page.state.packages = [installed('1.10.0')];
  await page.press('online-review-install');
  const [{ args }] = page.named('change_online');
  assert.equal(args.review, 'seen');
  assert.equal(args.change, 'install');
  assert.equal(args.allowNativeInjector, false);
  assert.equal(page.by('prompt').open, false);
  assert.equal(page.text('online-mod-state'), 'Version 1.10.0 is installed');
  assert.equal(page.by('online-change'), null);
  assert.ok(page.by('online-uninstall'));

  page.state.packages = [];
  await page.press('toast-undo');
  assert.equal(page.named('undo')[0].args.operationId, 'op-1');
  assert.equal(page.text('online-mod-state'), 'Not installed');
});

test('an update is offered for a lower version only', async () => {
  for (const [mod, state] of [
    [installed('1.10.0'), 'Version 1.10.0 is installed'],
    [installed('1.11.0'), 'Version 1.11.0 is installed'],
    [installed('1.9.0', { pinned: true, enabled: false }), 'Version 1.9.0 is installed · Disabled · Pinned'],
  ]) {
    const page = await open({ packages: [mod] });
    assert.equal(page.by('online-change'), null, state);
    assert.equal(page.text('online-mod-state'), state);
  }
  const { state, calls, by, press, named, text } = await open({ packages: [installed('1.9.0')] });
  assert.equal(by('online-change').getAttribute('aria-label'), 'Update Boats');
  state.packages = [installed('1.10.0')];
  await press('online-change');
  assert.equal(named('review_online')[0].args.change, 'update');
  await press('online-review-install');
  assert.equal(calls.filter(({ command }) => command === 'change_online')[0].args.change, 'update');
  assert.equal(text('online-mod-state'), 'Version 1.10.0 is installed');
});

test('a review names old versions, code, replaced files and known downloads', async () => {
  const update = change(
    'Boats',
    {
      replaced_version: '1.9.0',
      known_blake3: 'aa',
      plugins: ['a.dll'],
      native_libraries: ['b.dll'],
      replaced_names: { 'id-3': 'Team/Rafts' },
    },
    {
      overrides: [
        { destination: 'c.cfg', replaced_package: 'id-3' },
        { destination: 'e.cfg', replaced_package: 'Team/Loader' },
      ],
      kept_settings: ['config/d.cfg'],
    },
  );
  const page = await open({ answers: { review_online: report([update]) } });
  await page.press('online-change');
  const row = page.text('online-review-Team/Boats');
  assert.match(row, /Update from 1\.9\.0/);
  assert.match(row, /Plug-in codea\.dllNative codeb\.dllReplaces c\.cfg of Team\/RaftsReplaces e\.cfg of Team\/LoaderKeeps your config\/d\.cfg/);
  assert.match(page.text('prompt'), /1 mod, 1 file/);
  assert.doesNotMatch(page.text('prompt'), /first download/);
  assert.equal(page.text('online-review-approval'), 'Approval needed: native code.');
});

test('an install asks for native code and programs before it writes', async () => {
  const program = {
    operations: [{ source: 'b', destination: 'tool.exe' }],
    overrides: [{ destination: 'tool.exe', replaced_package: 'Team/Rafts' }],
  };
  const review = report(
    [change('Loader'), change('Boats', { native_libraries: ['b.dll'] }, program)],
    { executables: ['tool.exe'] },
  );
  const page = await open({ answers: { review_online: review } });
  await page.press('online-change');
  assert.match(
    page.text('online-review-Team/Boats'),
    /Native codeb\.dllProgramstool\.exeReplaces tool\.exe of Team\/Rafts/,
  );
  assert.doesNotMatch(page.text('online-review-Team/Loader'), /Programs/);
  assert.equal(
    page.text('online-review-approval'),
    'Approval needed: native code, 1 executable.',
  );
  assert.equal(page.by('online-review-install').disabled, false);
  await page.press('online-review-install');
  assert.equal(page.named('change_online').length, 0);
  assert.match(page.text('prompt'), /tool\.exe/);
  await page.press('ask-allow');
  const [{ args }] = page.named('change_online');
  assert.equal(args.allowNativeInjector, true);
  assert.deepEqual(args.allowExecutables, ['tool.exe']);
});

test('a blocked mod says why and cannot be installed', async () => {
  for (const [code, executable, text] of [
    ['EXISTING_FILE', null, /already has files/],
    ['EXECUTABLE_PAYLOAD', 'tool.exe', /has a program that Modn does not install/],
  ]) {
    const blockers = [{ code, executable, message: '' }];
    const mods = [change('Loader', {}, { blockers }), change('Boats')];
    const page = await open({ answers: { review_online: report(mods, { reviewable: false }) } });
    await page.press('online-change');
    assert.match(page.text('online-review-Team/Loader'), text);
    assert.equal(page.by('online-review-install').disabled, true);
    assert.match(page.text('prompt'), /Modn blocked this plan/);
  }
  const closed = await open({ answers: { review_online: report(undefined, { reviewable: false }) } });
  await closed.press('online-change');
  assert.equal(closed.by('online-review-install').disabled, true);
});

test('a review writes out the invisible characters of a file name', async () => {
  const name = 'a\u202Egpj.exe';
  const operations = [{ source: 'a', destination: name }];
  const mod = change('Boats', { plugins: [name] }, { operations });
  const page = await open({ answers: { review_online: report([mod], { executables: [name] }) } });
  await page.press('online-change');
  assert.equal(page.text('prompt').split('a<U+202E>gpj.exe').length, 4);
  await page.press('online-review-install');
  assert.match(page.text('prompt'), /a<U\+202E>gpj\.exe/);
  assert.ok(!page.text('prompt').includes('\u202E'));
});

test('a plan that changed is shown again before anything is written', async () => {
  for (const [code, text] of [
    ['PLAN_STALE', messageFor('PLAN_STALE')],
    ['PLAN_BLOCKED', 'Modn blocked this plan.'],
  ]) {
    let tries = 0;
    const page = await open({
      answers: {
        change_online: () => {
          tries += 1;
          return tries === 1 ? Promise.reject({ code }) : { operationId: 'op-1' };
        },
      },
    });
    await page.press('online-change');
    await page.press('online-review-install');
    assert.equal(page.named('review_online').length, 2);
    assert.equal(page.by('prompt').open, true);
    assert.equal(lastToast().textContent, text);
    await page.press('online-review-install');
    assert.equal(tries, 2);
    assert.equal(page.by('prompt').open, false);
  }
});

test('a needed mod that is not ready leads to the page where the user can fix it', async () => {
  const need = { package: 'Team/Loader', version: '5.5.0' };
  const catalog = { bucket: 'main', game_id: 'demo', mod_id: 'loader', version: '1' };
  for (const [unready, text, href] of [
    [{ ...need, reason: 'in_bucket', catalog }, /bucket main has it as loader/, `#/game/demo/mod/loader${PATH}`],
    [{ ...need, reason: 'older', installed: '5.4.0' }, /Team\/Loader 5\.5\.0, and version 5\.4\.0/, /online\/Team/],
    [{ ...need, reason: 'older', installed: '5.4.0', catalog }, /Update it first/, `#/game/demo/mod/loader${PATH}`],
    [{ ...need, reason: 'damaged', id: 'x' }, /needs Team\/Loader, and files of it changed/, `#/game/demo${PATH}`],
    [{ package: 'Team/Boats', reason: 'damaged', id: 'x' }, /^Files of this mod changed/, `#/game/demo${PATH}`],
  ]) {
    const page = await open({ answers: { review_online: report([], { unready }) } });
    await page.press('online-change');
    assert.equal(page.by('prompt'), null);
    assert.match(page.text('online-mod-problem'), text);
    assert.equal(page.by('online-mod-fix').hidden, false);
    if (typeof href === 'string') {
      assert.equal(page.by('online-mod-fix').href, href);
    } else {
      assert.match(page.by('online-mod-fix').href, href);
    }
  }
});

test('an install that stops half way shows what is installed after the review closes', async () => {
  const page = await open({ answers: { change_online: () => Promise.reject({ code: 'NETWORK' }) } });
  await page.press('online-change');
  await page.press('online-review-install');
  assert.equal(page.by('prompt').open, true);
  page.state.packages = [installed('1.10.0')];
  await page.press('online-review-close');
  assert.equal(page.text('online-mod-state'), 'Version 1.10.0 is installed');
});

test('a refused or current mod opens no review', async () => {
  const refused = await open({
    answers: { review_online: () => Promise.reject({ code: 'DEPENDENCY_MISSING' }) },
  });
  await refused.press('online-change');
  assert.equal(refused.text('online-mod-problem'), messageFor('DEPENDENCY_MISSING'));
  assert.equal(refused.by('online-change').disabled, false);

  const cycle = await open({
    packages: [installed('1.9.0')],
    answers: { review_online: () => Promise.reject({ code: 'PLAN_BLOCKED' }) },
  });
  await cycle.press('online-change');
  assert.match(cycle.text('online-mod-problem'), /"modn online update Team\/Boats --dry-run"/);

  const current = await open({
    packages: [installed('1.9.0')],
    answers: { review_online: report([]) },
  });
  await current.press('online-change');
  assert.equal(current.by('prompt'), null);
  assert.equal(lastToast().textContent, 'Boats is up to date');
});

test('leaving the page stops the download and closes the review', async () => {
  const slow = deferred();
  const leaving = await open({ answers: { review_online: () => slow.promise } });
  await leaving.press('online-change');
  leaving.controller.abort();
  const run = leaving.named('review_online')[0].args.runId;
  assert.equal(leaving.named('cancel_run')[0].args.runId, run);
  slow.resolve(report());
  await settle();
  assert.equal(leaving.by('prompt'), null);

  const reading = await open();
  await reading.press('online-change');
  reading.controller.abort();
  assert.equal(reading.by('prompt').open, false);
  assert.equal(reading.named('cancel_run').length, 0);
});

test('a write that fails after the user left the page says so in a toast', async () => {
  for (const code of ['NETWORK', 'PLAN_BLOCKED']) {
    const slow = deferred();
    const page = await open({ answers: { change_online: () => slow.promise } });
    await page.press('online-change');
    await page.press('online-review-install');
    page.controller.abort();
    slow.reject({ code });
    await settle();
    assert.equal(lastToast().textContent, messageFor(code));
    assert.equal(page.named('review_online').length, 1);
  }
});

test('the buttons stay when nothing changed, and the focus moves to the next one', async () => {
  const page = await open();
  const button = page.by('online-change');
  await page.press('online-change');
  await page.press('online-review-close');
  assert.equal(page.by('online-change'), button);
  button.focus();
  await page.press('online-change');
  page.state.packages = [installed('1.10.0')];
  await page.press('online-review-install');
  assert.equal(document.activeElement, page.by('online-uninstall'));
});

test('a mod of a bucket or a page without a game folder offers no install', async () => {
  const catalog = { bucket: 'main', mod: 'boats', name: 'Boats' };
  const carried = await open({ entry: { catalog } });
  assert.equal(carried.by('online-change'), null);
  assert.ok(carried.by('online-open-catalog'));
  assert.match(carried.text('online-mod-note'), /bucket main has this mod too\. A new install comes from there/);
  const older = await open({ entry: { catalog }, packages: [installed('1.9.0')] });
  assert.equal(older.by('online-change').getAttribute('aria-label'), 'Update Boats');
  const loose = await open({ ctx: { ...CTX, path: '' } });
  assert.equal(loose.by('online-change'), null);
  assert.equal(loose.text('online-mod-state'), 'Choose an installation first.');
  const failed = await open({ answers: { list_packages: () => Promise.reject({ code: 'STATE_ERROR' }) } });
  assert.equal(failed.text('online-mod-problem'), messageFor('STATE_ERROR'));
});

test('an uninstall removes the mod of this page', async () => {
  const other = { ...installed('1.0.0'), id: 'other' };
  other.provider = { ...other.provider, provider: 'elsewhere' };
  const page = await open({ packages: [other, installed('1.10.0')] });
  page.state.packages = [other];
  await page.press('online-uninstall');
  assert.equal(page.named('uninstall')[0].args.packageId, 'online-1');
  assert.equal(page.text('online-mod-state'), 'Not installed');
});

test('a later answer clears a failed one and frees a blocked button', async () => {
  let fails = false;
  const list = () => (fails ? Promise.reject({ code: 'STATE_ERROR' }) : [installed('1.9.0')]);
  const page = await open({
    answers: { list_packages: list, uninstall: () => Promise.reject({ code: 'PACKAGE_NEEDED' }) },
  });
  await page.press('online-uninstall');
  assert.equal(page.by('online-uninstall').disabled, true);
  fails = true;
  await page.press('online-change');
  await page.press('online-review-install');
  assert.equal(page.text('online-mod-problem'), messageFor('STATE_ERROR'));
  fails = false;
  await page.press('toast-undo');
  assert.equal(page.text('online-mod-problem'), '');
  assert.equal(page.by('online-uninstall').disabled, false);
});

test('a new change clears the problem of the one before it', async () => {
  const slow = deferred();
  const need = { package: 'Team/Loader', version: '5.5.0', reason: 'damaged', id: 'x' };
  const page = await open({
    packages: [installed('1.9.0')],
    answers: { review_online: report([], { unready: need }), uninstall: () => slow.promise },
  });
  await page.press('online-change');
  assert.equal(page.by('online-mod-fix').hidden, false);
  await page.press('online-uninstall');
  assert.equal(page.text('online-mod-problem'), '');
  assert.equal(page.by('online-mod-fix').hidden, true);
  slow.reject({ code: 'STATE_ERROR' });
  await settle();
  assert.equal(page.text('online-mod-problem'), messageFor('STATE_ERROR'));
});

test('an installed online mod in the library leads to its online page', () => {
  installDom();
  installWindow();
  const model = libraryModel({
    name: 'Team/Boats',
    release: null,
    package: { ...installed('1.9.0'), mod_id: null, version: null, catalog: null },
  });
  const tile = createTile(model, CTX, { onChanged: () => {}, operations: new Map() });
  const link = findByTestId(tile, 'mod-tile-details');
  assert.match(link.href, /#\/game\/demo\/online\/Team/);
  assert.match(tile.textContent, /Online mod · 1\.9\.0/);
});
