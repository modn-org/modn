import assert from 'node:assert/strict';
import test from 'node:test';

import { showPage } from '../../ui/js/library.js';
import { deferred, find, findAllByClass, findByTestId, fire, flush, lastToast } from './support/fake-dom.mjs';
import { GAME, mountGame } from './support/game-view.mjs';

const MODS = ['Alpha', 'Beta'].map((name) => ({
  id: name.toLowerCase(),
  bucket: 'main',
  name,
  version: '1.0',
}));
const PACKAGES = MODS.map(({ id }) => ({
  id: `p-${id}`,
  version: '1.0',
  catalog: { bucket: 'main', mod_id: id },
  enabled: true,
}));

/** A backend with two profiles, which switches, creates and deletes as `modn` does. */
function backend({ mods = MODS, packages = PACKAGES, ...answers } = {}) {
  const member = (id, enabled = true) => ({ package: id, rank: 1, enabled });
  const state = {
    profiles: [
      { name: 'default', active: true, packages: [member('p-alpha'), member('p-beta', false)] },
      { name: 'spare', active: false, packages: [] },
    ],
  };
  return {
    state,
    mods,
    packages,
    answers: {
      list_profiles: () => ({ profiles: state.profiles }),
      plan_profile_switch: ({ name }) => ({
        from: state.profiles.find((profile) => profile.active).name,
        to: name,
        entering: ['p-beta'],
        leaving: ['p-unlisted', 'p-alpha'],
        unrestorable: [],
        write: [{ path: 'b' }],
        remove: [{ path: 'a' }, { path: 'c' }],
      }),
      switch_profile: ({ name }) => {
        state.profiles = state.profiles.map((profile) => ({
          ...profile,
          active: profile.name === name,
        }));
        return { to: name, operationId: 'op-switch' };
      },
      create_profile: ({ name }) => {
        state.profiles = [...state.profiles, { name, active: false, packages: [] }];
        return {};
      },
      delete_profile: ({ name }) => {
        state.profiles = state.profiles.filter((profile) => profile.name !== name);
        return { deleted: name };
      },
      ...answers,
    },
  };
}

async function open(options) {
  const { state, ...setup } = backend(options);
  const view = await mountGame({ page: 'profiles', ...setup });
  const { root, calls } = view;
  const row = (name) => findByTestId(root, `profile-${name}`);
  const sent = (command) => calls.filter((call) => call.command === command).map((c) => c.args);
  return { ...view, state, row, sent };
}

test('an equal list on a new visit keeps the focus on its button', async () => {
  const reading = deferred();
  const view = await open();
  const answer = { profiles: structuredClone(view.state.profiles) };
  view.replies.list_profiles = () => reading.promise;
  for (const page of ['home', 'profiles']) {
    showPage({ ...GAME, page });
    await flush();
  }
  const change = findByTestId(view.row('spare'), 'profile-switch');
  change.focus();
  reading.resolve(answer);
  await flush();
  assert.equal(findByTestId(view.row('spare'), 'profile-switch'), change);
  assert.equal(document.activeElement, change);
});

async function press(root, testId) {
  findByTestId(root, testId).click();
  await flush();
  await flush();
}

async function submit(root) {
  let sentByBrowser = true;
  fire(find(root, (node) => node.tagName === 'FORM'), 'submit', {
    preventDefault: () => {
      sentByBrowser = false;
    },
  });
  await flush();
  assert.equal(sentByBrowser, false);
}

test('the page lists every profile, and the banner names the active one on each page', async () => {
  const { root, row } = await open();
  assert.match(row('default').textContent, /^defaultActive2 mods, 1 disabled$/);
  assert.equal(findByTestId(row('default'), 'profile-switch'), null);
  assert.equal(findByTestId(row('default'), 'profile-delete'), null);
  assert.match(row('spare').textContent, /No mods/);
  assert.match(root.textContent, /Uninstall removes a mod from every profile/);
  showPage({ ...GAME, page: 'home' });
  const link = findByTestId(root, 'library-profile');
  assert.equal(link.textContent, 'Profile: default');
  assert.equal(link.href, '#/game/demo/profiles?path=C%3A%2Fgame');
  assert.equal(link.hidden, false);
});

test('a switch starts only after a review that names the mods and the files', async () => {
  const { root, row, sent } = await open();
  await press(row('spare'), 'profile-switch');
  const review = findByTestId(row('spare'), 'profile-review');
  assert.equal(document.activeElement.textContent, 'Switch to spare');
  assert.match(review.textContent, /Turns on 1 mod: Beta/);
  assert.match(review.textContent, /Turns off 2 mods: Alpha, p-unlisted/);
  assert.match(review.textContent, /writes 1 file and removes 2 files/);
  assert.match(review.textContent, /A switch has no undo/);
  assert.deepEqual(sent('switch_profile'), []);

  await press(root, 'profile-switch-cancel');
  assert.equal(findByTestId(root, 'profile-review'), null);
  assert.equal(document.activeElement, findByTestId(row('spare'), 'profile-switch'));
  assert.deepEqual(sent('switch_profile'), []);
});

test('the review names the mods that Modn cannot turn on again', async () => {
  const plan = { from: 'default', entering: [], leaving: ['p-alpha', 'p-beta'], write: [], remove: [] };
  const review = async (unrestorable) => {
    const { root, row } = await open({ plan_profile_switch: () => ({ ...plan, unrestorable }) });
    await press(row('spare'), 'profile-switch');
    assert.equal(findByTestId(root, 'profile-switch-run').disabled, false);
    return findByTestId(root, 'profile-review').textContent;
  };
  assert.match(await review(['p-beta']), /no archive of 1 mod: Beta, and the switch takes their files away\. .*uninstall these mods, switch back/);
  assert.doesNotMatch(await review([]), /no archive/);
});

test('an open review reads its plan again each time that the page loads', async () => {
  let lost = [];
  let slow = null;
  let active = 'default';
  const planOf = (unrestorable) => ({
    from: 'default', to: 'spare', entering: [], leaving: [], write: [], remove: [], unrestorable,
  });
  const { root, row, state, sent } = await open({
    plan_profile_switch: () => slow?.promise ?? planOf(lost),
    delete_profile: ({ name }) => {
      state.profiles = state.profiles
        .filter((profile) => profile.name !== name)
        .map((profile) => ({ ...profile, active: profile.name === active }));
      return { deleted: name };
    },
    create_profile: () => {
      const extra = ['one', 'two', 'three'].map((name) => ({ name, active: false, packages: [] }));
      state.profiles = [...state.profiles, ...extra];
      return {};
    },
  });
  findByTestId(root, 'profile-name').value = 'one';
  await submit(root);
  const loadAgain = (name) => press(row(name), 'profile-delete');
  const text = () => findByTestId(root, 'profile-review')?.textContent;
  const run = () => findByTestId(root, 'profile-switch-run');
  await press(row('spare'), 'profile-switch');
  assert.doesNotMatch(text(), /no archive/);

  lost = ['p-alpha'];
  await loadAgain('one');
  assert.match(text(), /no archive of 1 mod: Alpha/);
  assert.equal(run().disabled, false);

  const first = deferred();
  slow = first;
  await loadAgain('two');
  assert.equal(run().disabled, true, 'an old plan starts no switch');
  await press(root, 'profile-switch-run');
  slow = null;
  lost = [];
  active = 'spare';
  first.resolve(planOf(['p-beta']));
  await flush();
  assert.match(text(), /no archive of 1 mod: Beta/);

  await loadAgain('three');
  assert.equal(text(), undefined, 'the review of a profile that is now active closes');
  assert.deepEqual(sent('switch_profile'), []);
});

test('a plan that arrives late does not replace a newer one', async () => {
  const plans = [deferred(), deferred()];
  let asked = 0;
  const planOf = (unrestorable) => ({
    from: 'default', to: 'spare', entering: [], leaving: [], write: [], remove: [], unrestorable,
  });
  const { root, row } = await open({ plan_profile_switch: () => plans[asked++].promise });
  await press(row('spare'), 'profile-switch');
  findByTestId(root, 'profile-name').value = 'one';
  await submit(root);
  assert.equal(asked, 2);
  plans[1].resolve(planOf(['p-alpha']));
  await flush();
  plans[0].resolve(planOf(['p-beta']));
  await flush();
  assert.match(findByTestId(root, 'profile-review').textContent, /no archive of 1 mod: Alpha/);
  assert.equal(findByTestId(root, 'profile-switch-run').disabled, false);
});

test('a finished switch updates the page and offers the way back, not Undo', async () => {
  const { root, row, sent } = await open();
  await press(row('spare'), 'profile-switch');
  await press(root, 'profile-switch-run');
  assert.deepEqual(sent('switch_profile').map(({ name }) => name), ['spare']);
  assert.match(row('spare').textContent, /Active/);
  assert.equal(findByTestId(root, 'profile-review'), null);
  assert.equal(findByTestId(root, 'library-profile').textContent, 'Profile: spare');
  assert.equal(document.activeElement.textContent, 'spare');
  assert.match(lastToast().textContent, /^Switched to spareSwitch back$/);

  showPage({ ...GAME, page: 'home' });
  await press(lastToast(), 'toast-switch-back');
  assert.deepEqual(sent('switch_profile').map(({ name }) => name), ['spare', 'default']);
  assert.equal(findByTestId(root, 'page-title').textContent, 'Profiles');
  assert.equal(findByTestId(root, 'library-profile').textContent, 'Profile: default');
});

test('a running switch can be cancelled, and then the page stays usable', async () => {
  const running = deferred();
  const { root, row, sent } = await open({ switch_profile: () => running.promise });
  await press(row('spare'), 'profile-switch');
  await press(root, 'profile-switch-run');
  assert.equal(findByTestId(root, 'profile-switch-cancel').disabled, true);
  await press(root, 'profile-switch-run');
  assert.equal(sent('cancel_run').length, 1);
  running.reject({ code: 'CANCELLED' });
  await flush();
  await flush();
  assert.match(lastToast().textContent, /Cancelled\. Nothing changed\./);
  assert.match(row('default').textContent, /Active/);
  assert.equal(findByTestId(root, 'profile-switch-run').disabled, false);
  assert.equal(findByTestId(root, 'profile-switch-cancel').disabled, false);
});

test('a refused plan or switch gives its reason beside the button', async () => {
  const plan = await open({
    plan_profile_switch: () => {
      throw { code: 'PROFILE_ARCHIVE_MISSING' };
    },
  });
  await press(plan.row('spare'), 'profile-switch');
  assert.match(findByTestId(plan.root, 'profile-review').textContent, /Uninstall that mod and install it again/);
  assert.equal(findByTestId(plan.root, 'profile-switch-run').disabled, true);

  const run = await open({
    switch_profile: () => {
      throw { code: 'PROFILE_DRIFT' };
    },
  });
  await press(run.row('spare'), 'profile-switch');
  await press(run.root, 'profile-switch-run');
  assert.match(findByTestId(run.root, 'profile-review').textContent, /not the one that Modn expects/);
  assert.match(run.row('default').textContent, /Active/);
});

test('an open review waits for the list, and then keeps its button and the focus', async () => {
  const list = {
    profiles: [
      { name: 'default', active: true, packages: [] },
      { name: 'spare', active: false, packages: [] },
    ],
  };
  let slow = null;
  const { root, row } = await open({
    list_profiles: () => slow?.promise ?? list,
    switch_profile: () => {
      throw { code: 'PLAN_STALE' };
    },
  });
  const run = () => findByTestId(root, 'profile-switch-run');
  await press(row('spare'), 'profile-switch');
  slow = deferred();
  run().focus();
  await submitName(root, 'one');
  assert.equal(run().disabled, true, 'the list is not here yet');
  run().blur();
  slow.resolve(list);
  await flush();
  assert.equal(run().disabled, false);
  assert.equal(document.activeElement, run());

  slow = null;
  await press(root, 'profile-switch-run');
  assert.equal(run().disabled, true, 'a refused switch waits for a new plan');
  await submitName(root, 'two');
  assert.equal(run().disabled, false);
});

async function submitName(root, name) {
  findByTestId(root, 'profile-name').value = name;
  await submit(root);
}

test('a switch that meets an interrupted operation offers Recover', async () => {
  const { root, row } = await open({
    switch_profile: () => {
      throw { code: 'PENDING_TRANSACTION' };
    },
  });
  await press(row('spare'), 'profile-switch');
  await press(root, 'profile-switch-run');
  assert.ok(findByTestId(root, 'library-recover'));
  assert.equal(findByTestId(root, 'profile-review'), null);
});

test('a new profile copies the active one unless the user chooses no mods', async () => {
  const { root, row, sent } = await open();
  const name = findByTestId(root, 'profile-name');
  name.value = '  copy ';
  await submit(root);
  const start = (id, checked) => {
    findByTestId(root, id).checked = checked;
  };
  start('profile-start-copy', false);
  start('profile-start-empty', true);
  name.value = 'clean';
  await submit(root);
  assert.deepEqual(
    sent('create_profile').map(({ name: created, copyOf }) => [created, copyOf]),
    [['copy', 'default'], ['clean', null]],
  );
  assert.ok(row('copy') && row('clean'));
  assert.equal(name.value, '');
});

test('the form explains a name that Modn cannot use', async () => {
  const { root, sent } = await open({
    create_profile: () => {
      throw { code: 'PROFILE_EXISTS' };
    },
  });
  const name = findByTestId(root, 'profile-name');
  const problem = () => findByTestId(root, 'profile-name-error').textContent;
  for (const [value, message] of [
    [' ', /Enter a name/],
    ['-x', /hyphen/],
  ]) {
    name.value = value;
    await submit(root);
    assert.match(problem(), message);
    assert.equal(name.getAttribute('aria-invalid'), 'true');
    assert.equal(document.activeElement, name);
  }
  assert.deepEqual(sent('create_profile'), []);
  fire(name, 'input');
  assert.equal(problem(), '');
  assert.equal(name.getAttribute('aria-invalid'), null);
  name.value = 'spare';
  await submit(root);
  assert.match(problem(), /this name exists/);
  assert.equal(name.value, 'spare', 'the refused name stays');
});

test('a profile leaves the list only after the user confirms', async () => {
  const kept = await open({ delete_profile: () => null });
  await press(kept.row('spare'), 'profile-delete');
  assert.ok(kept.row('spare'));
  assert.equal(lastToast(), null);

  const { row, sent } = await open();
  await press(row('spare'), 'profile-delete');
  assert.deepEqual(sent('delete_profile').map(({ name }) => name), ['spare']);
  assert.equal(row('spare'), null);
  assert.match(lastToast().textContent, /Profile spare deleted/);
  assert.equal(document.activeElement.textContent, 'default');
});

test('a button that waits for an answer keeps the keyboard focus', async () => {
  const blur = () => document.activeElement.blur();
  const { root, row } = await open({
    delete_profile: () => {
      blur();
      return null;
    },
    create_profile: () => {
      blur();
      return {};
    },
  });
  const drop = findByTestId(row('spare'), 'profile-delete');
  drop.focus();
  await press(row('spare'), 'profile-delete');
  assert.equal(document.activeElement, drop);

  const create = findByTestId(root, 'profile-create');
  create.focus();
  findByTestId(root, 'profile-name').value = 'one';
  await submit(root);
  assert.equal(document.activeElement, create);
});

test('a list that does not load says why and hides the form', async () => {
  const { root } = await open({
    list_profiles: () => {
      throw { code: 'STATE_ERROR' };
    },
  });
  assert.match(findByTestId(root, 'profiles-status').textContent, /did not load.*manager state/);
  assert.equal(find(root, (node) => node.tagName === 'FORM').hidden, true);
  assert.equal(findByTestId(root, 'library-profile').hidden, true);
});

test('a mod that the profile does not use says so, and one click enables it', async () => {
  const packages = PACKAGES.map((pkg) => ({ ...pkg, enabled: pkg.id === 'p-alpha' }));
  const { root, sent } = await open({ packages });
  showPage({ ...GAME, page: 'installed' });
  await flush();
  const tile = (id) => findByTestId(root, `mod-tile-${id}`);
  const state = (id) => findAllByClass(tile(id), 'modn-tile__state')[0].textContent;
  assert.equal(state('alpha'), 'Installed');
  assert.equal(findByTestId(tile('alpha'), 'mod-enable'), null);
  assert.equal(state('beta'), 'Installed · Disabled');
  packages[1].enabled = true;
  await press(tile('beta'), 'mod-enable');
  assert.deepEqual(sent('enable_mod').map(({ packageId }) => packageId), ['p-beta']);
  assert.equal(state('beta'), 'Installed');
  assert.match(lastToast().textContent, /Beta enabled/);
});
