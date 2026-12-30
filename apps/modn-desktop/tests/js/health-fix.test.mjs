import assert from 'node:assert/strict';
import test from 'node:test';

import { showPage } from '../../ui/js/library.js';
import { nextStepOf, UNREAD_MODS } from '../../ui/js/library/health-text.js';
import { browseAnswer } from './support/browse-answer.mjs';
import { deferred, findAllByClass, findByTestId, flush, lastToast } from './support/fake-dom.mjs';
import { GAME, mountGame } from './support/game-view.mjs';

const MODS = ['alpha', 'lovely'].map((id) => ({
  id,
  bucket: 'main',
  name: id === 'alpha' ? 'Alpha' : 'Lovely Injector',
  version: '1.0',
}));
const packageOf = (id, enabled = true) => ({
  id: `p-${id}`,
  version: '1.0',
  enabled,
  catalog: { bucket: 'main', mod_id: id },
});
const finding = (code, pkg = null) => ({
  severity: 'problem',
  code,
  package: pkg,
  files: pkg ? 1 : 0,
});

/** A game whose check reports `findings` until a write with `op` succeeds. */
async function open(findings, op, reply = () => ({}), packages = [packageOf('alpha')], answers = {}) {
  let left = findings;
  const view = await mountGame({
    mods: MODS,
    packages,
    answers: {
      check_health: () => ({ findings: left, profile: 'main set' }),
      [op]: async (args) => {
        const answer = await reply(args);
        if (answer !== null) {
          left = [];
        }
        return answer;
      },
      ...answers,
    },
  });
  await settle();
  const panel = findByTestId(view.root, 'health-panel');
  findByTestId(view.root, 'library-health').click();
  const fix = () => findByTestId(panel, 'health-fix');
  const sent = (command) => view.calls.filter((call) => call.command === command);
  return { ...view, panel, fix, sent };
}

const member = (id) => ({ package: id, rank: 1, enabled: true });
const PROFILES = {
  list_profiles: {
    profiles: [
      { name: 'main set', active: true, packages: [member('p-alpha'), member('p-beta')] },
      { name: 'spare', active: false, packages: [] },
    ],
  },
  plan_profile_order: { changes: [] },
  plan_profile_switch: { from: 'main set', entering: [], leaving: [], unrestorable: [], write: [], remove: [] },
};

/** A game on its Profiles page, with one mod that Repair can fix. */
async function openProfiles(repair, answers = {}) {
  const view = await open(
    [finding('OWNED_FILE_MISSING', 'p-alpha')],
    'repair_mod',
    repair,
    undefined,
    { ...PROFILES, ...answers },
  );
  showPage({ ...GAME, page: 'profiles' });
  await settle();
  const find = (id) => findByTestId(view.root, id);
  return { ...view, find, plans: () => view.sent('plan_profile_switch').length };
}

async function settle() {
  for (let turn = 0; turn < 6; turn += 1) {
    await flush();
  }
}

async function press(button) {
  button.focus();
  button.click();
  button.blur();
  await settle();
}

test('a switch and Apply order wait for a fix', async () => {
  const running = deferred();
  const view = await openProfiles(() => running.promise);
  const { find, plans } = view;
  find('profile-switch').click();
  find('priority-down').click();
  await settle();
  const disabled = () => ['profile-switch-run', 'priority-apply'].map((id) => find(id).disabled);
  assert.deepEqual(disabled(), [false, false]);
  await press(view.fix());
  assert.deepEqual(disabled(), [true, true]);
  for (const page of ['home', 'profiles']) {
    showPage({ ...GAME, page });
    await settle();
  }
  assert.deepEqual(disabled(), [true, true], 'a read during the fix ends no wait');
  const before = plans();
  running.reject({ code: 'PROFILE_DRIFT' });
  await settle();
  assert.deepEqual(disabled(), [false, false]);
  assert.equal(plans(), before + 1);

  const last = deferred();
  view.replies.repair_mod = () => last.promise;
  await press(view.fix());
  view.controller.abort();
  last.reject({ code: 'PROFILE_DRIFT' });
  await settle();
  assert.equal(plans(), before + 1, 'nothing reads after the user left');
});

test('a switch review that opens during a fix waits for it', async () => {
  const running = deferred();
  const { find, plans, fix, replies, root } = await openProfiles(() => running.promise);
  await press(fix());
  replies.plan_profile_switch = () => {
    throw { code: 'PENDING_TRANSACTION' };
  };
  find('profile-switch').click();
  await settle();
  assert.equal(plans(), 1);
  assert.equal(find('profile-switch-run').disabled, true);
  assert.equal(findByTestId(root, 'library-recover'), null, 'the operation in progress is the fix');
  replies.plan_profile_switch = PROFILES.plan_profile_switch;
  running.resolve({});
  await settle();
  assert.equal(plans(), 2);
  assert.equal(find('profile-switch-run').disabled, false);
});

test('a waiting switch review closes when its profile is active after the fix', async () => {
  const running = deferred();
  const { find, fix, replies } = await openProfiles(() => running.promise);
  await press(fix());
  find('profile-switch').click();
  await settle();
  replies.list_profiles = {
    profiles: [{ name: 'spare', active: true, packages: [member('p-alpha')] }],
  };
  running.resolve({});
  await settle();
  assert.equal(find('profile-review'), null);
});

test('a fix that starts while the switch review reads its plan stops the switch', async () => {
  const running = deferred();
  const plan = deferred();
  const { find, plans, fix } = await openProfiles(() => running.promise, {
    plan_profile_switch: () => plan.promise,
  });
  find('profile-switch').click();
  await settle();
  await press(fix());
  plan.resolve(PROFILES.plan_profile_switch);
  await settle();
  assert.equal(find('profile-switch-run').disabled, true);
  running.resolve({});
  await settle();
  assert.equal(plans(), 2);
  assert.equal(find('profile-switch-run').disabled, false);
});

test('a switch that ends without a result during a fix waits for the fix', async () => {
  for (const code of ['CANCELLED', 'PROFILE_DRIFT', 'CONFLICT']) {
    const switching = deferred();
    const running = deferred();
    const { find, plans, fix } = await openProfiles(() => running.promise, {
      switch_profile: () => switching.promise,
    });
    find('profile-switch').click();
    await settle();
    find('profile-switch-run').click();
    await settle();
    await press(fix());
    const before = plans();
    switching.reject({ code });
    await settle();
    assert.equal(find('profile-switch-run').disabled, true, code);
    running.resolve({});
    await settle();
    assert.equal(find('profile-switch-run').disabled, false, code);
    assert.equal(plans(), before + 1, code);
  }
});

test('Switch back during a fix starts once, after the fix', async () => {
  const running = deferred();
  let current = 'main set';
  const { find, fix, sent } = await openProfiles(() => running.promise, {
    list_profiles: () => ({
      profiles: PROFILES.list_profiles.profiles.map((profile) => ({
        ...profile,
        active: profile.name === current,
      })),
    }),
    plan_profile_switch: () => ({ ...PROFILES.plan_profile_switch, from: current }),
    switch_profile: ({ name }) => {
      current = name;
      return {};
    },
  });
  find('profile-switch').click();
  await settle();
  find('profile-switch-run').click();
  await settle();
  assert.equal(current, 'spare');
  const back = findByTestId(document.body, 'toast-switch-back');
  await press(fix());
  back.click();
  await settle();
  assert.equal(sent('switch_profile').length, 1);
  running.resolve({});
  await settle();
  assert.deepEqual(
    sent('switch_profile').map(({ args }) => args.name),
    ['spare', 'main set'],
  );
});

test('a switch waits for the install of a loader and for its question', async () => {
  const running = deferred();
  const view = await open(
    [finding('LOVELY_MISSING')],
    'install_mod',
    () => running.promise,
    undefined,
    PROFILES,
  );
  showPage({ ...GAME, page: 'profiles' });
  await settle();
  findByTestId(view.root, 'profile-switch').click();
  await settle();
  const disabled = () => findByTestId(view.root, 'profile-switch-run').disabled;
  assert.equal(disabled(), false);
  view.fix().click();
  await settle();
  assert.equal(disabled(), true);
  running.reject({ code: 'NATIVE_INJECTOR_NOT_ALLOWED' });
  await settle();
  assert.ok(findByTestId(document.body, 'ask-allow'));
  assert.equal(disabled(), true);
  findByTestId(document.body, 'ask-decline').click();
  await settle();
  assert.equal(disabled(), false);
});

for (const [code, label, op, expected] of [
  ['OWNED_FILE_MISSING', 'Repair', 'repair_mod', { packageId: 'p-alpha', name: 'Alpha' }],
  ['OWNED_FILE_MODIFIED', 'Repair', 'repair_mod', { packageId: 'p-alpha', name: 'Alpha' }],
  ['WINNER_MISMATCH', 'Repair', 'apply_profile', { name: 'main set' }],
  ['REQUIRED_PACKAGE_OFF', 'Enable', 'enable_mod', { packageId: 'p-alpha' }],
]) {
  test(`one click fixes ${code} and checks the game again`, async () => {
    const { fix, sent, panel, root } = await open([finding(code, 'p-alpha')], op);
    assert.equal(fix().textContent, label);
    assert.equal(fix().getAttribute('aria-label'), `${label} Alpha`);
    assert.equal(sent('check_health').length, 1);
    await press(fix());
    assert.equal(sent(op).length, 1);
    assert.deepEqual(sent(op)[0].args, { gameId: 'demo', path: 'C:/game', ...expected });
    assert.equal(sent('check_health').length, 2);
    assert.equal(fix(), null);
    assert.equal(findByTestId(root, 'library-health').textContent, 'No problems found');
    assert.match(lastToast().textContent, /^Alpha (repaired|enabled)/);
    assert.equal(document.activeElement, findAllByClass(panel, 'modn-health__title')[0]);
  });
}

test('a missing loader installs with its approvals', async () => {
  let refused = true;
  const { fix, sent } = await open([finding('LOVELY_MISSING')], 'install_mod', () => {
    if (refused) {
      refused = false;
      throw { code: 'NATIVE_INJECTOR_NOT_ALLOWED' };
    }
    return { operation_id: 'op-1' };
  });
  assert.match(fix().textContent, /Install Lovely/);
  fix().click();
  await settle();
  assert.equal(sent('check_health').length, 1);
  findByTestId(document.body, 'ask-allow').click();
  await settle();
  assert.deepEqual(
    sent('install_mod').map(({ args }) => [args.modId, args.allowNativeInjector]),
    [
      ['lovely', false],
      ['lovely', true],
    ],
  );
  assert.equal(sent('check_health').length, 2);
  assert.equal(fix(), null);
});

test('leaving the game closes the approval question of a fix', async () => {
  const { fix, controller, sent } = await open([finding('LOVELY_MISSING')], 'install_mod', () => {
    throw { code: 'NATIVE_INJECTOR_NOT_ALLOWED' };
  });
  fix().click();
  await settle();
  assert.ok(findByTestId(document.body, 'ask-allow'));
  controller.abort();
  assert.equal(findByTestId(document.body, 'ask-allow'), null);
  assert.equal(sent('install_mod').length, 1);
});

test('a loader that is off is enabled, and one that is on has no button', async () => {
  const off = await open([finding('LOVELY_MISSING')], 'enable_mod', undefined, [
    packageOf('lovely', false),
  ]);
  assert.equal(off.fix().getAttribute('aria-label'), 'Enable Lovely');
  await press(off.fix());
  assert.equal(off.sent('enable_mod')[0].args.packageId, 'p-lovely');

  const on = await open([finding('LOVELY_MISSING')], 'enable_mod', undefined, [packageOf('lovely')]);
  assert.equal(on.fix(), null);
});

test('a user who keeps the changed files sees no message and can ask again', async () => {
  const { fix, sent } = await open([finding('OWNED_FILE_MODIFIED', 'p-alpha')], 'repair_mod', () => null);
  const button = fix();
  await press(button);
  assert.equal(lastToast(), null);
  assert.equal(sent('check_health').length, 1);
  assert.equal(button.disabled, false);
  assert.equal(document.activeElement, button);
});

test('a refused fix names the mod and the reason, and the finding stays', async () => {
  const { fix, panel, root } = await open([finding('OWNED_FILE_MISSING', 'p-alpha')], 'repair_mod', () => {
    throw { code: 'PROFILE_ARCHIVE_MISSING', message: 'raw CLI text' };
  });
  await press(fix());
  assert.match(lastToast().textContent, /^Alpha: Modn has no archive/);
  assert.doesNotMatch(root.textContent, /raw CLI text/);
  assert.match(panel.textContent, /is missing from the game/);
  assert.equal(fix().disabled, false);
});

test('an interrupted operation offers Recover, from a fix and from the check', async () => {
  const pending = () => {
    throw { code: 'PENDING_TRANSACTION' };
  };
  const fixed = await open([finding('WINNER_MISMATCH', 'p-alpha')], 'apply_profile', pending);
  assert.equal(findByTestId(fixed.root, 'library-recover'), null);
  await press(fixed.fix());
  assert.ok(findByTestId(fixed.root, 'library-recover'));

  const checked = await mountGame({ mods: MODS, answers: { check_health: pending } });
  await settle();
  assert.ok(findByTestId(checked.root, 'library-recover'));
});

test('a repair that finds other files checks the game again', async () => {
  const { fix, sent } = await open([finding('OWNED_FILE_MODIFIED', 'p-alpha')], 'repair_mod', () => {
    throw { code: 'PROFILE_DRIFT' };
  });
  await press(fix());
  assert.match(lastToast().textContent, /^Alpha: Modn did not repair the mod/);
  assert.equal(sent('check_health').length, 2);
  assert.equal(fix().disabled, false);
});

test('a check that lists the finding no more keeps its open question until the user leaves', async () => {
  const { panel, fix, replies, controller } = await open([finding('LOVELY_MISSING')], 'install_mod', () => {
    throw { code: 'NATIVE_INJECTOR_NOT_ALLOWED' };
  });
  fix().click();
  await settle();
  replies.check_health = { findings: [], profile: 'main set' };
  for (let checks = 0; checks < 2; checks += 1) {
    findByTestId(panel, 'health-again').click();
    await settle();
  }
  assert.equal(fix(), null);
  assert.ok(findByTestId(document.body, 'ask-allow'));
  controller.abort();
  assert.equal(findByTestId(document.body, 'ask-allow'), null);
});

test('a finding says what to do when the installed mods did not load', async () => {
  const { fix, panel } = await open(
    [finding('OWNED_FILE_MISSING', 'p-alpha'), finding('LOVELY_MISSING'), finding('OWNED_FILE_UNSAFE', 'p-alpha')],
    'repair_mod',
    undefined,
    undefined,
    {
      browse: ({ filters }) => {
        if (filters.state === 'installed') {
          throw { code: 'STATE_BUSY' };
        }
        return browseAnswer(MODS, [], filters);
      },
    },
  );
  assert.equal(fix(), null);
  assert.equal(panel.textContent.split(UNREAD_MODS).length - 1, 2);
  assert.match(panel.textContent, /Move the link or the folder away\./);
});

test('a new check keeps the button of a running fix', async () => {
  const running = deferred();
  const { fix, panel, sent } = await open(
    [finding('OWNED_FILE_MISSING', 'p-alpha')],
    'repair_mod',
    () => running.promise,
  );
  const button = fix();
  await press(button);
  assert.equal(button.disabled, true);
  findByTestId(panel, 'health-again').click();
  await settle();
  assert.equal(sent('check_health').length, 2);
  assert.equal(fix(), button);
  button.click();
  running.resolve({});
  await settle();
  assert.equal(sent('repair_mod').length, 1);
  assert.equal(fix(), null);
});

test('a finding without a fix says the next step and has no button', async () => {
  const { fix, panel } = await open([finding('OWNED_FILE_UNSAFE', 'p-alpha')], 'repair_mod');
  assert.equal(fix(), null);
  assert.match(panel.textContent, /Move the link or the folder away\./);
  assert.equal(nextStepOf({ code: 'LOVELY_PRESENT', severity: 'info' }), '');
  assert.match(nextStepOf({ code: 'NEW_CODE', severity: 'warning' }), /Copy the diagnostics/);
  assert.equal(nextStepOf({ code: 'NEW_CODE', severity: 'info' }), '');
});
