import assert from 'node:assert/strict';
import test from 'node:test';

import { deferred, findAllByClass, findByTestId, flush } from './support/fake-dom.mjs';
import { countCalls, ENTRY, openTab, PACKAGE, page, texts } from './support/mod-page.mjs';

const PLAN = {
  plan: {
    operations: [
      { destination: 'Mods/alpha/main.lua', bytes: 1536 },
      { destination: 'Mods/alpha/art.png', bytes: 512 },
    ],
  },
};

test('the files of a new mod come from one read of the install plan', async () => {
  const { root, calls, text } = await openTab('files', {
    entries: [ENTRY],
    answers: { plan_install: PLAN },
  });
  assert.equal(text('files-status'), 'An install writes 2 files · 2 KiB.');
  assert.deepEqual(findByTestId(root, 'files-list').children.map(texts), [
    ['Mods/alpha/main.lua', '1.5 KiB'],
    ['Mods/alpha/art.png', '512 B'],
  ]);
  findByTestId(root, 'tab-description').click();
  findByTestId(root, 'tab-files').click();
  findByTestId(root, 'details-plan').click();
  await flush();
  assert.equal(countCalls(calls, 'plan_install'), 1);
  assert.equal(findAllByClass(document.body, 'modn-review__row').length, 2);
});

test('a blocked plan shows its reasons in the tab and in the review', async () => {
  const { root, text } = await openTab('files', {
    entries: [ENTRY],
    answers: {
      plan_install: {
        plan: {
          ...PLAN.plan,
          blockers: [
            { code: 'EXISTING_FILE', message: 'Occupied or unsafe target: Mods/alpha/main.lua' },
            { code: 'EXISTING_FILE', message: 'Occupied or unsafe target: Mods/alpha/art.png' },
            { code: 'EXECUTABLE_PAYLOAD', message: 'Executable payload: evil.exe' },
            { code: 'A_RULE_OF_THE_GAME', message: 'raw text' },
          ],
        },
      },
    },
  });
  assert.equal(text('files-status'), 'Modn blocked this plan.');
  assert.deepEqual(reasons(root), [
    'The game already has files where this mod puts its own. Move them away first.',
    'The archive has a program that Modn does not install.',
    'Modn does not accept the files of this archive for this game.',
  ]);
  findByTestId(root, 'details-plan').click();
  await flush();
  assert.deepEqual(
    findAllByClass(document.body, 'modn-review__blocker').map((node) => node.textContent),
    reasons(root),
  );
});

test('a program that the user can approve is a question and not a refusal', async () => {
  const executable = 'engine/tools/scc.exe';
  const { root, text } = await openTab('files', {
    entries: [ENTRY],
    answers: {
      plan_install: {
        plan: {
          ...PLAN.plan,
          blockers: [{ code: 'EXECUTABLE_PAYLOAD', message: 'raw', executable }],
        },
        approval: { required: true, uncovered: { executables: [executable] } },
      },
    },
  });
  assert.equal(
    text('files-status'),
    'An install writes 2 files · 2 KiB. Modn asks for your approval first: 1 executable.',
  );
  assert.deepEqual(reasons(root), []);
});

const NO_ARCHIVE = {
  plan: null,
  archive_needed: 'Modn downloads it from https://example.com/a.zip',
  source: { kind: 'https' },
};

test('Files reads the plan again after an install that Modn refused', async () => {
  let report = NO_ARCHIVE;
  const { root, text, calls } = await openTab('files', {
    entries: [ENTRY],
    answers: {
      plan_install: () => report,
      install_mod: () => {
        report = { plan: { ...PLAN.plan, blockers: [{ code: 'EXISTING_FILE' }] } };
        throw { code: 'PLAN_BLOCKED' };
      },
    },
  });
  assert.match(text('files-status'), /has not downloaded this archive yet/);
  findByTestId(root, 'op-button').click();
  await flush();
  assert.equal(text('files-status'), 'Modn blocked this plan.');
  assert.equal(reasons(root).length, 1);
  assert.equal(countCalls(calls, 'plan_install'), 2);
});

test('an install that ends reads the plan of the old page no more', async () => {
  let packages = [];
  const { root, calls } = await openTab('files', {
    entries: [ENTRY],
    answers: {
      plan_install: NO_ARCHIVE,
      list_packages: () => packages,
      install_mod: () => {
        packages = [PACKAGE];
        return {};
      },
    },
  });
  findByTestId(root, 'op-button').click();
  await flush();
  assert.equal(countCalls(calls, 'plan_install'), 1);
});

for (const [name, settle] of [
  ['answer', (read) => read.resolve(NO_ARCHIVE)],
  ['failure', (read) => read.reject({ code: 'UNSUPPORTED' })],
]) {
  test(`an older ${name} for the plan does not replace a newer one`, async () => {
    const reads = [];
    const { root, text } = await openTab('files', {
      entries: [ENTRY],
      answers: {
        plan_install: () => {
          const read = deferred();
          reads.push(read);
          return read.promise;
        },
        install_mod: () => {
          throw { code: 'CONFLICT' };
        },
      },
    });
    findByTestId(root, 'op-button').click();
    await flush();
    assert.equal(reads.length, 2);
    reads[1].resolve(PLAN);
    await flush();
    settle(reads[0]);
    await flush();
    assert.equal(text('files-status'), 'An install writes 2 files · 2 KiB.');
  });
}

test('an install that ends after the user left the page reads no plan', async () => {
  const install = deferred();
  const { root, calls, controller } = await openTab('files', {
    entries: [ENTRY],
    answers: { plan_install: NO_ARCHIVE, install_mod: () => install.promise },
  });
  findByTestId(root, 'op-button').click();
  await flush();
  controller.abort();
  install.reject({ code: 'CONFLICT' });
  await flush();
  assert.equal(countCalls(calls, 'plan_install'), 1);
});

test('a reload after an operation reads the plan of the new page once', async () => {
  let packages = [{ ...PACKAGE, archive_blake3: ENTRY.blake3 }];
  const { root, calls } = await openTab('files', {
    entries: [ENTRY],
    answers: {
      plan_install: PLAN,
      list_packages: () => packages,
      uninstall: () => {
        packages = [];
        return {};
      },
    },
  });
  assert.equal(countCalls(calls, 'plan_install'), 0);
  findByTestId(root, 'op-button').click();
  await flush();
  assert.equal(countCalls(calls, 'plan_install'), 1);
});

test('Files says what comes first when the files are not known yet', async () => {
  const executable = 'engine/tools/scc.exe';
  const program = { code: 'EXECUTABLE_PAYLOAD', executable };
  const asked = await openTab('files', {
    entries: [ENTRY],
    answers: {
      plan_install: {
        plan: { operations: [], blockers: [program, { code: 'NO_INSTALLABLE_FILES' }] },
        approval: { required: true, uncovered: { executables: [executable] } },
      },
    },
  });
  assert.equal(asked.text('files-status'), 'Modn asks for your approval first: 1 executable.');

  const framework = await openTab('files', {
    entries: [ENTRY],
    answers: {
      plan_install: {
        plan: { ...PLAN.plan, blockers: [{ code: 'REDSCRIPT_NOT_INSTALLED' }] },
        dependencies: [{ reference: 'main/demo/redscript', state: 'missing', source: { kind: 'https' } }],
      },
    },
  });
  assert.equal(
    framework.text('files-status'),
    'An install writes 2 files · 2 KiB. It also installs 1 required mod. Modn checks the files of this mod again after that.',
  );
  assert.deepEqual(reasons(framework.root), []);

  const empty = await openTab('files', { entries: [ENTRY], answers: { plan_install: { plan: {} } } });
  assert.equal(empty.text('files-status'), 'An install writes 0 files · 0 B.');
});

function reasons(root) {
  return findAllByClass(root, 'modn-files__blocker').map((node) => node.textContent);
}

test('each reason for a refusal shows in the tab and in the review', async () => {
  const required = (state, more = {}) => ({
    reference: `main/demo/${state}`,
    version: '2.0',
    archive: null,
    source: { kind: 'https' },
    state,
    ...more,
  });
  const { root, text } = await openTab('files', {
    entries: [ENTRY],
    answers: {
      plan_install: {
        ...PLAN,
        conflicts: ['main/demo/alpha conflicts with installed txn-1 (main/demo/beta)', 'main/demo/alpha conflicts with installed txn-2 (archive 0a1b)', 'other text'],
        dependencies: [
          required('ready'),
          required('damaged'),
          required('other_release'),
          required('missing'),
          required('missing', { reference: 'main/demo/manual', source: { kind: 'manual' } }),
          required('missing', { source: { kind: 'manual' }, archive: 'C:/cache/a.zip' }),
        ],
      },
    },
  });
  assert.equal(text('files-status'), 'Modn blocked this plan.');
  assert.deepEqual(reasons(root), [
    'alpha does not work with the installed mod beta.',
    'alpha does not work with a mod that you installed from an archive.',
    'other text',
    'Files of the required mod damaged changed or are missing. Install damaged again first.',
    'This mod needs other_release 2.0, and another version is installed. Update other_release first.',
    'Modn cannot download the required mod manual. Install it from its archive first.',
  ]);
  findByTestId(root, 'details-plan').click();
  await flush();
  const review = findAllByClass(document.body, 'modn-review__blocker');
  assert.deepEqual(review.map((node) => node.textContent), reasons(root));
  assert.deepEqual([...new Set(review.map((node) => node.dataset.code))], [
    'CONFLICT',
    'DEPENDENCY_MISSING',
  ]);
});

test('the file count names the required mods that come with the install', async () => {
  const missing = { reference: 'main/demo/base', state: 'missing', source: { kind: 'https' } };
  const status = async (dependencies) => {
    const answers = { plan_install: { ...PLAN, dependencies } };
    return (await openTab('files', { entries: [ENTRY], answers })).text('files-status');
  };
  assert.equal(
    await status([missing, { ...missing, state: 'ready' }]),
    'An install writes 2 files · 2 KiB. It also installs 1 required mod.',
  );
  assert.match(await status([missing, missing]), /installs 2 required mods\.$/);
});

test('an archive that Modn does not have yet is not an empty plan', async () => {
  const report = NO_ARCHIVE;
  const { root, text } = await openTab('files', { entries: [ENTRY], answers: { plan_install: report } });
  const expected =
    'Modn has not downloaded this archive yet, so it does not know the files. Install downloads it.';
  assert.equal(text('files-status'), expected);
  assert.deepEqual(findByTestId(root, 'files-list').children, []);
  findByTestId(root, 'details-plan').click();
  await flush();
  const review = (id) => findByTestId(document.body, id).textContent;
  assert.equal(review('details-plan-empty'), expected);
  assert.equal(
    review('details-plan-approval'),
    'Modn asks for an approval when the archive needs one.',
  );
  assert.equal(
    findAllByClass(document.body, 'modn-review__status')[0].textContent,
    'The files are not known yet.',
  );

  const manual = await openTab('files', {
    entries: [ENTRY],
    answers: { plan_install: { ...report, source: { kind: 'manual' } } },
  });
  assert.equal(
    manual.text('files-status'),
    'Modn cannot download this archive, so it does not know the files yet.',
  );
});

test('a failed read of the plan shows why, and the next visit reads again', async () => {
  let failing = true;
  const { root, text } = await openTab('files', {
    entries: [ENTRY],
    answers: {
      plan_install: () => {
        if (failing) throw { code: 'NETWORK_ERROR' };
        return PLAN;
      },
    },
  });
  const status = findByTestId(root, 'files-status');
  assert.equal(status.classList.contains('modn-status--error'), true);
  failing = false;
  findByTestId(root, 'tab-files').click();
  await flush();
  assert.equal(text('files-status'), 'An install writes 2 files · 2 KiB.');
  assert.equal(status.classList.contains('modn-status--error'), false);
});

test('the files of an installed mod are the ones that Modn owns', async () => {
  const files = [{ destination: 'Mods/alpha.lua', bytes: 3 * 1024 * 1024 }];
  const own = await openTab('files', { packages: [{ ...PACKAGE, files, directories: ['Mods/kit'] }] });
  assert.equal(own.text('files-status'), 'Modn owns 1 file · 3 MiB.');
  assert.deepEqual(findByTestId(own.root, 'files-list').children.map(texts), [
    ['Mods/alpha.lua', '3 MiB'],
    ['Mods/kit/'],
  ]);
  assert.equal(countCalls(own.calls, 'plan_install'), 0);
  assert.equal(findByTestId(own.root, 'details-plan').hidden, true, 'no release has a plan');
});
