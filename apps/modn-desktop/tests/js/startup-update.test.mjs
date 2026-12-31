import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';

import {
  findAllByClass,
  findByTestId,
  flush,
  installDom,
  installWindow,
  lastToast,
} from './support/fake-dom.mjs';

const FOUND = { status: 'available', version: '0.12.0', notes: 'New.', channel: 'stable' };

async function startApp(name, answers) {
  const document = installDom();
  for (const id of ['modn-view', 'modn-theme-host']) {
    const host = document.createElement('div');
    host.id = id;
    document.body.append(host);
  }
  const rail = document.createElement('nav');
  rail.className = 'modn-rail';
  for (const id of ['nav-home', 'nav-settings']) {
    const link = document.createElement('a');
    link.className = 'modn-rail__link';
    link.dataset.testid = id;
    rail.append(link);
  }
  document.body.append(rail);
  const calls = [];
  const { window, timers } = installWindow({
    invoke: async (command, args) => {
      calls.push([command, args]);
      const answer = answers[command];
      if (answer instanceof Error) {
        throw answer;
      }
      return answer ?? {};
    },
  });
  let route = () => {};
  let hash = '';
  window.addEventListener = (type, listener) => {
    route = type === 'hashchange' ? listener : route;
  };
  window.location = {
    get hash() {
      return hash;
    },
    set hash(next) {
      if (next !== hash) {
        hash = next;
        route();
      }
    },
  };
  await import(`../../ui/js/app.js?case=${name}`);
  await flush(60);
  return { document, timers, calls, names: () => calls.map(([command]) => command) };
}

const ON = { version: '0.11.0', channel: 'stable', checkOnStartup: true };

test('a found update waits for an answer, and the answer installs it on Settings', async () => {
  const { document, timers, calls } = await startApp('found', {
    update_settings: ON,
    check_for_update: FOUND,
    list_games: [],
    take_nxm_links: [],
    detect_games: { installations: [] },
  });
  const toast = lastToast();
  assert.match(toast.textContent, /Modn v0\.12\.0 is available/);
  assert.equal(timers.size, 0, 'no timer removes the offer');

  findAllByClass(toast, 'modn-toast__action')[0].click();
  await flush(60);
  assert.equal(window.location.hash, '#/settings');
  assert.ok(findByTestId(document.body, 'settings-updates'));
  const install = calls.filter(([command]) => command === 'install_update');
  assert.equal(install.length, 1);
  assert.equal(install[0][1].version, '0.12.0');
  assert.equal(typeof install[0][1].runId, 'string', 'the user can cancel this run');
  assert.equal(findByTestId(document.body, 'nav-settings').getAttribute('aria-current'), 'page');
  assert.equal(findByTestId(document.body, 'nav-home').getAttribute('aria-current'), null);
});

test('the user can put a found update off', async () => {
  const { names } = await startApp('later', {
    update_settings: ON,
    check_for_update: FOUND,
    list_games: [],
    take_nxm_links: [],
    detect_games: { installations: [] },
  });
  findByTestId(lastToast(), 'toast-dismiss').click();
  await flush();
  assert.equal(lastToast(), null);
  assert.equal(names().includes('install_update'), false);
});

test('Modn makes no update check at startup when the setting is off', async () => {
  const { names } = await startApp('off', {
    update_settings: { ...ON, checkOnStartup: false },
    check_for_update: FOUND,
    list_games: [],
    take_nxm_links: [],
    detect_games: { installations: [] },
  });
  assert.ok(names().includes('update_settings'));
  assert.equal(names().includes('check_for_update'), false);
  assert.equal(lastToast(), null);
});

test('an app that is up to date says nothing at startup', async () => {
  const { names } = await startApp('current', {
    update_settings: ON,
    check_for_update: { status: 'up_to_date', version: '0.11.0', channel: 'stable' },
    list_games: [],
    take_nxm_links: [],
    detect_games: { installations: [] },
  });
  assert.ok(names().includes('check_for_update'));
  assert.equal(lastToast(), null);
});

test('the rail names the Settings link', () => {
  const page = readFileSync(new URL('../../ui/index.html', import.meta.url), 'utf8');
  const link = page.match(/<a[^>]*data-testid="nav-settings"[\s\S]*?<\/a>/)?.[0] ?? '';
  assert.match(link, /href="#\/settings"/);
  assert.match(link, /aria-label="Settings"|>\s*Settings\s*</);
});
