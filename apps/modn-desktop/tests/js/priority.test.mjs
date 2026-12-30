import assert from 'node:assert/strict';
import test from 'node:test';

import { showPage } from '../../ui/js/library.js';
import { dropPlace } from '../../ui/js/library/reorder.js';
import { deferred, findAllByClass, findByTestId, fire, flush, lastToast } from './support/fake-dom.mjs';
import { GAME, mountGame } from './support/game-view.mjs';

const MODS = ['Alpha', 'Beta', 'Gamma'].map((name) => ({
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
const CHANGE = { path: 'Mods/shared.lua', action: 'replace', from: 'p-alpha', to: 'p-beta' };
const HEIGHT = 40;

/** A backend that keeps the order of the default profile as `modn` does. */
async function open({
  order = ['p-alpha', 'p-beta', 'p-gamma'],
  page = 'profiles',
  packages = PACKAGES,
  ...answers
} = {}) {
  const state = { order, off: new Set() };
  const view = await mountGame({
    page,
    mods: MODS,
    packages,
    answers: {
      list_profiles: () => ({
        profiles: [
          {
            name: 'default',
            active: true,
            packages: state.order.map((id, index) => ({
              package: id,
              rank: index + 1,
              enabled: !state.off.has(id),
            })),
          },
        ],
      }),
      plan_profile_order: { changes: [CHANGE] },
      set_profile_order: ({ packages }) => {
        state.order = packages;
        return { changes: [CHANGE] };
      },
      ...answers,
    },
  });
  await flush();
  const { root, calls } = view;
  const find = (id) => findByTestId(root, id);
  const items = () => findAllByClass(root, 'modn-priority__item');
  return {
    ...view,
    state,
    find,
    items,
    names: () => findAllByClass(root, 'modn-priority__name').map((node) => node.textContent),
    ranks: () => findAllByClass(root, 'modn-priority__rank').map((node) => node.textContent),
    text: () => find('priority-status').textContent,
    button: (id, way) => findByTestId(find(`priority-p-${id}`), `priority-${way}`),
    sent: (command) => calls.filter((call) => call.command === command).map(({ args }) => args),
  };
}

async function press(button) {
  button.focus();
  button.click();
  await flush();
}

test('the list shows the mods of the active profile, winner first', async () => {
  const view = await open({ order: ['p-beta', 'p-gone', 'p-alpha'] });
  assert.deepEqual(view.names(), ['Beta', 'p-gone', 'Alpha']);
  assert.deepEqual(view.ranks(), ['1', '2', '3']);
  assert.equal(view.find('priority').hidden, false);
  assert.equal(view.find('priority-review').hidden, true);
  assert.equal(view.button('beta', 'up').disabled, true);
  assert.equal(view.button('beta', 'down').disabled, false);
  assert.equal(view.button('alpha', 'down').disabled, true);
  assert.equal(view.button('alpha', 'up').getAttribute('aria-label'), 'Move Alpha up');

  const one = await open({ order: ['p-beta'] });
  assert.equal(one.find('priority').hidden, true, 'one mod has no order');
});

test('several moves show their files and apply in one command', async () => {
  const view = await open();
  await press(view.button('gamma', 'up'));
  assert.deepEqual(view.sent('plan_profile_order').at(-1).packages, ['p-alpha', 'p-gamma', 'p-beta']);
  await press(view.button('beta', 'up'));
  await press(view.button('beta', 'up'));
  assert.deepEqual(view.names(), ['Beta', 'Alpha', 'Gamma']);
  assert.deepEqual(view.ranks(), ['1', '2', '3']);
  assert.equal(view.text(), 'Beta is now 1 of 3. 1 file changes its winner.');
  const [file] = findAllByClass(view.find('priority-review'), 'modn-files__row');
  assert.deepEqual(file.children.map((node) => node.textContent), ['Mods/shared.lua', 'Alpha → Beta']);
  assert.deepEqual(view.sent('set_profile_order'), []);
  assert.deepEqual(view.state.order, ['p-alpha', 'p-beta', 'p-gamma']);

  await press(view.find('priority-apply'));
  await flush();
  const sent = view.sent('set_profile_order');
  assert.deepEqual(sent.map(({ name, packages }) => [name, packages]), [
    ['default', ['p-beta', 'p-alpha', 'p-gamma']],
  ]);
  assert.match(lastToast().textContent, /Priority order applied/);
  assert.equal(view.find('priority-review').hidden, true);
  assert.deepEqual(view.names(), ['Beta', 'Alpha', 'Gamma']);
  assert.equal(document.activeElement.textContent, 'Priority');
  assert.equal(view.sent('list_profiles').length, 2, 'the page reads the profile again');
});

test('an applied order stays when the next read of the profile fails', async () => {
  let reads = 0;
  const packages = ['p-alpha', 'p-beta'].map((id) => ({ package: id, rank: 1, enabled: true }));
  const view = await open({
    list_profiles: () => {
      reads += 1;
      if (reads > 1) throw { code: 'STATE_ERROR' };
      return { profiles: [{ name: 'default', active: true, packages }] };
    },
  });
  await press(view.button('beta', 'up'));
  await press(view.find('priority-apply'));
  assert.deepEqual(view.names(), ['Beta', 'Alpha']);
  assert.equal(view.find('priority-review').hidden, true);
});

test('a move keeps the focus on a button that still works', async () => {
  const view = await open();
  const up = view.button('gamma', 'up');
  await press(up);
  assert.equal(document.activeElement, up);
  await press(up);
  assert.equal(document.activeElement, view.button('gamma', 'down'));
  await press(view.button('alpha', 'down'));
  assert.equal(document.activeElement, view.button('alpha', 'up'));
});

test('Discard brings the saved order back', async () => {
  const view = await open();
  await press(view.button('beta', 'up'));
  await press(view.find('priority-discard'));
  assert.deepEqual(view.names(), ['Alpha', 'Beta', 'Gamma']);
  assert.equal(view.find('priority-review').hidden, true);
  assert.equal(view.text(), 'The moves are discarded.');
  assert.deepEqual(view.sent('set_profile_order'), []);
});

test('moves back to the saved order need no plan and no Apply', async () => {
  const view = await open();
  await press(view.button('beta', 'up'));
  await press(view.button('beta', 'down'));
  assert.equal(view.sent('plan_profile_order').length, 1);
  assert.equal(view.find('priority-review').hidden, true);
  assert.equal(view.text(), 'Beta is now 2 of 3.');
});

test('only the plan of the last move counts', async () => {
  const reads = [];
  const view = await open({
    plan_profile_order: () => {
      reads.push(deferred());
      return reads.at(-1).promise;
    },
  });
  await press(view.button('beta', 'up'));
  await press(view.button('gamma', 'up'));
  assert.equal(view.find('priority-apply').disabled, true);
  reads[1].resolve({ changes: [] });
  await flush();
  reads[0].resolve({ changes: [CHANGE, CHANGE] });
  await flush();
  assert.equal(view.text(), 'Gamma is now 2 of 3. No file changes its winner.');
  assert.equal(view.find('priority-apply').disabled, false);

  const late = await open({ plan_profile_order: () => reads[2].promise });
  reads.push(deferred());
  await press(late.button('beta', 'up'));
  await press(late.find('priority-discard'));
  reads[2].reject({ code: 'STATE_ERROR' });
  await flush();
  assert.equal(late.text(), 'The moves are discarded.');
});

test('a plan that Modn refuses says why and cannot be applied', async () => {
  const view = await open({
    plan_profile_order: () => {
      throw { code: 'PROFILE_DRIFT' };
    },
  });
  await press(view.button('beta', 'up'));
  assert.match(view.text(), /not the one that Modn expects/);
  assert.equal(view.find('priority-apply').disabled, true);
  assert.equal(view.find('priority-discard').disabled, false);
});

test('a failed apply keeps the moves and the old order of the profile', async () => {
  const view = await open({
    set_profile_order: () => {
      throw { code: 'PROFILE_FAILED' };
    },
  });
  await press(view.button('beta', 'up'));
  view.find('priority-apply').focus();
  view.find('priority-apply').click();
  view.find('priority-apply').blur();
  await flush();
  assert.deepEqual(view.names(), ['Beta', 'Alpha', 'Gamma']);
  assert.equal(document.activeElement, view.find('priority-apply'));
  assert.equal(view.text(), 'Modn could not change the profile.');
  assert.equal(view.find('priority-apply').disabled, false);
  assert.deepEqual(view.state.order, ['p-alpha', 'p-beta', 'p-gamma']);
  assert.equal(lastToast(), null);
});

test('nothing moves while the order is applied', async () => {
  const running = deferred();
  const view = await open({ set_profile_order: () => running.promise });
  await press(view.button('beta', 'up'));
  await press(view.find('priority-apply'));
  for (const way of ['up', 'down']) {
    assert.equal(view.button('alpha', way).disabled, true);
  }
  assert.equal(view.find('priority-discard').disabled, true);
  layOut(view);
  const send = drag(view, 'p-gamma');
  send('pointerdown', 100);
  send('pointermove', 5);
  send('pointerup', 5);
  assert.deepEqual(view.names(), ['Beta', 'Alpha', 'Gamma']);
  running.reject({ code: 'PROFILE_FAILED' });
  await flush();
  assert.equal(view.button('alpha', 'up').disabled, false);
});

test('a profile that changed elsewhere shows its new mods', async () => {
  const view = await open({
    set_profile_order: () => {
      view.state.order = ['p-gamma', 'p-alpha'];
      throw { code: 'INVALID_ARGUMENTS' };
    },
  });
  await press(view.button('beta', 'up'));
  await press(view.find('priority-apply'));
  await flush();
  assert.deepEqual(view.names(), ['Gamma', 'Alpha']);
  assert.equal(view.find('priority-review').hidden, true);
  assert.match(view.text(), /The mods of this profile changed/);
});

test('an interrupted operation shows Recover', async () => {
  const view = await open({
    plan_profile_order: () => {
      throw { code: 'PENDING_TRANSACTION' };
    },
  });
  await press(view.button('beta', 'up'));
  assert.equal(findByTestId(view.root, 'library-recover').disabled, false);
  assert.match(view.text(), /needs recovery/);
});

test('waiting moves show their files again after each read of the profile', async () => {
  let changes = [];
  let refusal = null;
  let slow = null;
  const view = await open({
    create_profile: {},
    plan_profile_order: () => {
      if (refusal) throw refusal;
      return slow?.promise ?? { changes };
    },
  });
  const apply = view.find('priority-apply');
  await readAgain(view);
  assert.equal(view.text(), '', 'a list without moves says nothing');
  await press(view.button('beta', 'up'));
  assert.equal(view.text(), 'Beta is now 1 of 3. No file changes its winner.');

  changes = [CHANGE];
  slow = deferred();
  apply.focus();
  await readAgain(view);
  assert.equal(apply.disabled, true, 'an old preview applies nothing');
  apply.blur();
  slow.resolve({ changes });
  await flush();
  assert.equal(view.text(), 'This order is not applied yet. 1 file changes its winner.');
  assert.equal(findAllByClass(view.find('priority-review'), 'modn-files__row').length, 1);
  assert.equal(apply.disabled, false);
  assert.equal(document.activeElement, apply);

  slow = null;
  slow = deferred();
  await readAgain(view);
  apply.blur();
  slow.reject({ code: 'PROFILE_DRIFT' });
  slow = null;
  refusal = { code: 'PROFILE_DRIFT' };
  await flush();
  assert.equal(apply.disabled, true);
  assert.equal(document.activeElement.textContent, 'Priority');
  refusal = null;
  await readAgain(view);
  assert.equal(apply.disabled, false, 'a repair elsewhere makes the moves possible again');
  assert.deepEqual(view.sent('set_profile_order'), []);
});

test('Apply stops when the page starts to read the profile', async () => {
  let reading = null;
  const packages = ['p-alpha', 'p-beta'].map((id) => ({ package: id, rank: 1, enabled: true }));
  const answer = { profiles: [{ name: 'default', active: true, packages }] };
  const view = await open({ create_profile: {}, list_profiles: () => reading?.promise ?? answer });
  await press(view.button('beta', 'up'));
  assert.equal(view.find('priority-apply').disabled, false);
  reading = deferred();
  await readAgain(view);
  assert.equal(view.find('priority-apply').disabled, true);
  reading.resolve(answer);
  await flush();
  assert.equal(view.find('priority-apply').disabled, false);
});

test('a read during a failed apply compares the moves again after it', async () => {
  const running = deferred();
  const view = await open({ create_profile: {}, set_profile_order: () => running.promise });
  await press(view.button('beta', 'up'));
  await press(view.find('priority-apply'));
  await readAgain(view);
  assert.equal(view.sent('plan_profile_order').length, 1);
  assert.equal(view.text(), 'Applying the order…');
  running.reject({ code: 'PROFILE_FAILED' });
  await flush();
  assert.equal(view.sent('plan_profile_order').length, 2);
  assert.equal(view.find('priority-apply').disabled, false);
});

test('Apply waits for a running Enable and compares the moves after it', async () => {
  const running = deferred();
  let changes = [];
  const view = await open({
    enable_mod: () => running.promise,
    plan_profile_order: () => ({ changes }),
    packages: PACKAGES.map((entry) => ({ ...entry, enabled: entry.id !== 'p-gamma' })),
  });
  await press(view.button('beta', 'up'));
  showPage({ ...GAME, page: 'installed' });
  await flush();
  findByTestId(view.root, 'mod-enable').click();
  showPage({ ...GAME, page: 'profiles' });
  await flush();
  const apply = view.find('priority-apply');
  assert.equal(apply.disabled, true);
  await press(view.button('beta', 'down'));
  await press(view.button('beta', 'up'));
  assert.equal(apply.disabled, true, 'a move during the change offers no Apply');
  assert.equal(view.sent('plan_profile_order').length, 1);
  changes = [CHANGE];
  running.resolve({ package: 'p-gamma' });
  await flush();
  await flush();
  assert.equal(view.text(), 'This order is not applied yet. 1 file changes its winner.');
  assert.equal(apply.disabled, false);
});

test('a failed Enable gives Apply back', async () => {
  const view = await open({
    enable_mod: () => Promise.reject({ code: 'PROFILE_FAILED' }),
    packages: PACKAGES.map((entry) => ({ ...entry, enabled: entry.id !== 'p-gamma' })),
  });
  await press(view.button('beta', 'up'));
  showPage({ ...GAME, page: 'installed' });
  await flush();
  findByTestId(view.root, 'mod-enable').click();
  await flush();
  assert.equal(view.sent('list_profiles').length, 1);
  assert.equal(view.sent('plan_profile_order').length, 2);
  showPage({ ...GAME, page: 'profiles' });
  await flush();
  assert.equal(view.find('priority-apply').disabled, false);
});

test('a failed read of the profile compares the moves and gives Apply back', async () => {
  let broken = false;
  const packages = ['p-alpha', 'p-beta'].map((id) => ({ package: id, rank: 1, enabled: true }));
  const view = await open({
    create_profile: {},
    list_profiles: () => {
      if (broken) throw { code: 'STATE_ERROR' };
      return { profiles: [{ name: 'default', active: true, packages }] };
    },
  });
  await press(view.button('beta', 'up'));
  broken = true;
  await readAgain(view);
  await flush();
  assert.equal(view.text(), 'This order is not applied yet. 1 file changes its winner.');
  assert.equal(view.find('priority-apply').disabled, false);
});

test('a read that ends after the user left compares nothing', async () => {
  const reading = deferred();
  const view = await open({ create_profile: {} });
  await press(view.button('beta', 'up'));
  view.replies.list_profiles = () => reading.promise;
  await readAgain(view);
  view.controller.abort();
  reading.reject({ code: 'STATE_ERROR' });
  await flush();
  assert.equal(view.sent('plan_profile_order').length, 1);
});

test('a refused order shows the saved order, also when the next read fails', async () => {
  let broken = false;
  const view = await open({
    plan_profile_order: () => {
      if (!broken) {
        broken = true;
        view.replies.list_profiles = () => Promise.reject({ code: 'STATE_ERROR' });
        throw { code: 'INVALID_ARGUMENTS' };
      }
      return { changes: [CHANGE] };
    },
  });
  await press(view.button('beta', 'up'));
  await flush();
  assert.deepEqual(view.names(), ['Alpha', 'Beta', 'Gamma']);
  assert.match(view.text(), /Modn discarded the moves/);
  await press(view.button('gamma', 'up'));
  assert.deepEqual(view.names(), ['Alpha', 'Gamma', 'Beta']);
  assert.deepEqual(view.sent('plan_profile_order').at(-1).packages, [
    'p-alpha',
    'p-gamma',
    'p-beta',
  ]);
});

test('a failed apply during a read waits for the read and keeps its reason', async () => {
  const running = deferred();
  const reading = deferred();
  const view = await open({ create_profile: {}, set_profile_order: () => running.promise });
  const answer = view.replies.list_profiles();
  await press(view.button('beta', 'up'));
  await press(view.find('priority-apply'));
  view.replies.list_profiles = () => reading.promise;
  await readAgain(view);
  running.reject({ code: 'PROFILE_FAILED' });
  await flush();
  assert.equal(view.find('priority-apply').disabled, true);
  reading.resolve(answer);
  await flush();
  assert.equal(view.find('priority-apply').disabled, false);

  const again = deferred();
  view.replies.set_profile_order = () => again.promise;
  view.replies.list_profiles = () => answer;
  await press(view.find('priority-apply'));
  await readAgain(view);
  again.reject({ code: 'PROFILE_FAILED' });
  await flush();
  assert.equal(view.text(), 'Modn could not change the profile. 1 file changes its winner.');
});

test('Apply takes no focus after an applied, discarded or refused order', async () => {
  const view = await open();
  const apply = view.find('priority-apply');
  const moveWithoutFocus = async (id, way) => {
    document.activeElement.blur();
    view.button(id, way).click();
    await flush();
    assert.equal(document.activeElement, document.body);
  };
  await press(view.button('beta', 'up'));
  await press(apply);
  await moveWithoutFocus('gamma', 'up');

  apply.focus();
  const plan = view.replies.plan_profile_order;
  view.replies.plan_profile_order = () => new Promise(() => {});
  view.button('alpha', 'up').click();
  await flush();
  view.replies.plan_profile_order = plan;
  await press(view.find('priority-discard'));
  await moveWithoutFocus('gamma', 'up');

  view.replies.set_profile_order = () => Promise.reject({ code: 'INVALID_ARGUMENTS' });
  apply.focus();
  apply.click();
  apply.blur();
  await flush();
  await flush();
  assert.equal(document.activeElement.textContent, 'Priority');
  await moveWithoutFocus('gamma', 'up');
});

test('a refused order of an equal profile discards the moves and does not repeat', async () => {
  const view = await open({
    plan_profile_order: () => {
      throw { code: 'INVALID_ARGUMENTS' };
    },
  });
  await press(view.button('beta', 'up'));
  await flush();
  assert.equal(view.sent('plan_profile_order').length, 1);
  assert.deepEqual(view.names(), ['Alpha', 'Beta', 'Gamma']);
  assert.match(view.text(), /The mods of this profile changed/);
});

test('names that arrive late keep the focus on the move button', async () => {
  const names = deferred();
  const view = await open({ page: 'home' });
  const browse = view.replies.browse;
  view.replies.browse = (args) =>
    args.filters.pageSize === 100 ? names.promise.then(() => browse(args)) : browse(args);
  showPage({ ...GAME, page: 'profiles' });
  await flush();
  view.button('beta', 'down').focus();
  names.resolve();
  await flush();
  assert.deepEqual(view.names(), ['Alpha', 'Beta', 'Gamma']);
  assert.equal(document.activeElement, view.button('beta', 'down'));
});

async function readAgain(view) {
  findByTestId(view.root, 'profile-name').value = 'spare';
  fire(view.root.querySelector('.modn-profiles__form'), 'submit', { preventDefault() {} });
  await flush();
}

test('moves stay when the page reads the same profile again', async () => {
  const view = await open({ create_profile: {} });
  await press(view.button('beta', 'up'));
  const [first] = view.items();
  await readAgain(view);
  assert.equal(view.sent('list_profiles').length, 2);
  assert.deepEqual(view.names(), ['Beta', 'Alpha', 'Gamma']);
  assert.equal(view.items()[0], first, 'an equal list keeps its rows');
  assert.equal(view.find('priority-review').hidden, false);
});

test('only the Profiles page reads the names, and it reads them once', async () => {
  const view = await open({ page: 'home' });
  const forNames = () => view.asked().filter(({ pageSize }) => pageSize === 100).length;
  assert.equal(forNames(), 0);
  for (const page of ['profiles', 'home', 'profiles']) {
    showPage({ ...GAME, page });
    await flush();
  }
  assert.deepEqual(view.names(), ['Alpha', 'Beta', 'Gamma']);
  assert.equal(forNames(), 1);
});

test('a dropped item lands before the first item below the pointer', () => {
  const middles = [20, 60, 100];
  assert.deepEqual([-50, 19, 21, 61, 101, 900].map((y) => dropPlace(middles, 0, y)), [0, 0, 0, 1, 2, 2]);
  assert.deepEqual([-50, 19, 21, 61, 101, 900].map((y) => dropPlace(middles, 2, y)), [0, 0, 1, 2, 2, 2]);
});

function layOut(view) {
  let onKey = null;
  document.addEventListener = (type, listener) => {
    onKey = type === 'keydown' ? listener : onKey;
  };
  document.removeEventListener = () => {
    onKey = null;
  };
  globalThis.requestAnimationFrame = () => 1;
  globalThis.cancelAnimationFrame = () => {};
  for (const item of view.items()) {
    item.getBoundingClientRect = () => {
      const [, shift = 0] = /^0 (-?[\d.]+)px$/.exec(item.style.translate) || [];
      return { top: item.parentNode.children.indexOf(item) * HEIGHT + Number(shift), height: HEIGHT };
    };
  }
  return { escape: () => onKey?.({ key: 'Escape', preventDefault() {}, stopPropagation() {} }) };
}

function drag(view, id) {
  const handle = findAllByClass(view.find(`priority-${id}`), 'modn-priority__handle')[0];
  handle.setPointerCapture = () => {};
  const send = (type, clientY, more = {}) =>
    fire(handle, type, { pointerId: 1, button: 0, clientY, preventDefault() {}, ...more });
  return send;
}

const marks = (view) =>
  view.items().map((item) => /--drop(-end)?/.exec(item.className)?.[0] ?? '');

test('a drag shows where the mod lands, and the drop is one move', async () => {
  const view = await open();
  layOut(view);
  const send = drag(view, 'p-alpha');
  send('pointerdown', 10);
  send('pointermove', 75);
  assert.equal(view.items()[0].style.translate, '0 65px');
  assert.deepEqual(marks(view), ['', '--drop-end', '']);
  send('pointermove', 110);
  assert.equal(view.items()[0].style.translate, '0 100px');
  assert.deepEqual(marks(view), ['', '', '--drop-end']);
  assert.deepEqual(view.names(), ['Alpha', 'Beta', 'Gamma'], 'the list waits for the drop');
  send('pointerup', 110);
  send('lostpointercapture', 110);
  await flush();
  assert.deepEqual(view.names(), ['Beta', 'Gamma', 'Alpha']);
  assert.deepEqual(marks(view), ['', '', '']);
  assert.equal(view.items()[2].style.translate, '');
  assert.equal(view.sent('plan_profile_order').length, 1);

  const back = drag(view, 'p-alpha');
  back('pointerdown', 100);
  back('pointermove', 5);
  assert.deepEqual(marks(view), ['--drop', '', '']);
  back('pointerup', 5);
  assert.deepEqual(view.names(), ['Alpha', 'Beta', 'Gamma']);
});

test('Escape, a lost pointer, a second pointer and another button move nothing', async () => {
  const view = await open();
  const { escape } = layOut(view);
  const send = drag(view, 'p-alpha');
  for (const stop of [escape, () => send('lostpointercapture', 110)]) {
    send('pointerdown', 10);
    send('pointermove', 110);
    stop();
    assert.equal(view.items()[0].style.translate, '');
    send('pointerup', 110);
  }
  send('pointerdown', 10);
  send('pointermove', 110, { pointerId: 2 });
  send('pointerup', 110, { pointerId: 2 });
  assert.deepEqual(marks(view), ['', '', '']);
  send('pointerup', 10);
  assert.equal(view.text(), '', 'a drop in place is no move');
  send('pointerdown', 10, { button: 2 });
  send('pointermove', 110);
  send('pointerup', 110);
  await flush();
  assert.deepEqual(view.names(), ['Alpha', 'Beta', 'Gamma']);
  assert.deepEqual(view.sent('plan_profile_order'), []);
});

test('a drag near the edge of the window scrolls the page', async () => {
  const view = await open();
  layOut(view);
  let frame = null;
  const scrolled = [];
  globalThis.requestAnimationFrame = (run) => {
    frame = run;
    return 1;
  };
  globalThis.cancelAnimationFrame = () => {
    frame = null;
  };
  window.innerHeight = 200;
  window.scrollBy = (_x, y) => scrolled.push(Math.sign(y));
  const send = drag(view, 'p-gamma');
  send('pointerdown', 100);
  const later = performance.now() + 1000;
  frame(later);
  assert.deepEqual(scrolled, []);
  send('pointermove', 195);
  frame(later + 16);
  send('pointermove', 5);
  frame(later + 32);
  assert.deepEqual(scrolled, [1, -1]);
  send('pointerup', 100);
  assert.equal(frame, null, 'the scrolling stops with the drag');
});

test('a held mod goes back when the user leaves the game', async () => {
  const view = await open();
  const { escape } = layOut(view);
  const [item] = view.items();
  const send = drag(view, 'p-alpha');
  send('pointerdown', 10);
  send('pointermove', 110);
  view.controller.abort();
  assert.equal(item.style.translate, '');
  escape();
  send('pointerup', 110);
  assert.deepEqual(view.sent('plan_profile_order'), []);
});
