import assert from 'node:assert/strict';
import test from 'node:test';

import { absentMods, chosenRequest, createSuggestionSheet } from '../../ui/js/library/suggestion.js';
import {
  deferred,
  findByTestId,
  flush,
  installDom,
  installWindow,
} from './support/fake-dom.mjs';

const CTX = { gameId: 'balatro', path: 'C:/game' };
const SUGGESTION = {
  bucket: 'main',
  id: 'essentials',
  name: 'Essentials',
  summary: 'Frameworks first.',
  mods: [
    { id: 'lovely', name: 'Lovely', version: '1.0', native_injector: true, installed: false },
    { id: 'steamodded', name: 'Steamodded', version: '2.0', installed: false },
    { id: 'talisman', name: 'Talisman', version: '3.0', installed: true },
  ],
};

test('installed mods are not offered', () => {
  assert.deepEqual(
    absentMods(SUGGESTION).map((mod) => mod.id),
    ['lovely', 'steamodded'],
  );
});

test('a checked native-code mod is approved and an unchecked mod is skipped', () => {
  const mods = absentMods(SUGGESTION);
  assert.deepEqual(chosenRequest(mods, new Set(['lovely'])), {
    skip: ['steamodded'],
    native: true,
  });
  assert.deepEqual(chosenRequest(mods, new Set(['steamodded'])), {
    skip: ['lovely'],
    native: false,
  });
  assert.equal(chosenRequest(mods, new Set()), null);
});

test('Install selected installs the checked mods of the collection', async () => {
  installDom();
  const calls = [];
  installWindow({
    invoke: async (command, args) => {
      calls.push({ command, args });
      return {};
    },
  });
  let answered = 0;
  const sheet = createSuggestionSheet(SUGGESTION, CTX, {
    hooks: {},
    launchUndo: null,
    onAnswered: async () => {
      answered += 1;
    },
  });
  assert.equal(findByTestId(sheet.element, 'suggestion-mod-talisman'), null);
  const steamodded = findByTestId(sheet.element, 'suggestion-mod-steamodded');
  assert.equal(steamodded.checked, true, 'each absent mod is preselected');
  steamodded.checked = false;
  for (const listener of steamodded.listeners.get('change')) {
    listener();
  }
  findByTestId(sheet.element, 'suggestion-install').click();
  await flush();
  const install = calls.find((call) => call.command === 'install_collection');
  assert.ok(install, 'the sheet installs through install_collection');
  assert.equal(install.args.collection, 'essentials');
  assert.equal(install.args.bucket, 'main');
  assert.deepEqual(install.args.skip, ['steamodded']);
  assert.equal(install.args.allowNativeInjector, true);
  assert.equal(answered, 1);
});

test('Not now declines the suggestion', async () => {
  installDom();
  const calls = [];
  installWindow({
    invoke: async (command, args) => {
      calls.push({ command, args });
      return {};
    },
  });
  let answered = 0;
  const sheet = createSuggestionSheet(SUGGESTION, CTX, {
    hooks: {},
    launchUndo: null,
    onAnswered: async () => {
      answered += 1;
    },
  });
  findByTestId(sheet.element, 'suggestion-decline').click();
  await flush();
  assert.deepEqual(calls.find((call) => call.command === 'decline_collection').args, {
    gameId: 'balatro',
    bucket: 'main',
    collection: 'essentials',
  });
  assert.equal(answered, 1);
});

test('a running install locks its options and keeps the Cancel button', async () => {
  installDom();
  const writing = deferred();
  installWindow({
    invoke: async (command) => {
      if (command === 'install_collection') {
        return writing.promise;
      }
      return {};
    },
  });
  const sheet = createSuggestionSheet(SUGGESTION, CTX, {
    hooks: {},
    launchUndo: null,
    onAnswered: async () => {},
  });
  const lovely = findByTestId(sheet.element, 'suggestion-mod-lovely');
  const steamodded = findByTestId(sheet.element, 'suggestion-mod-steamodded');
  const install = findByTestId(sheet.element, 'suggestion-install');
  install.click();
  await flush();
  assert.equal(install.dataset.state, 'running');
  assert.equal(lovely.disabled, true, 'option inputs lock during the operation');
  assert.equal(steamodded.disabled, true);
  for (const box of [lovely, steamodded]) {
    box.checked = false;
    for (const listener of box.listeners.get('change')) {
      listener();
    }
  }
  assert.equal(
    install.disabled,
    false,
    'a checkbox change cannot disable the active Cancel button',
  );
  assert.equal(install.textContent, 'Cancel');
  writing.resolve({ operationId: 'op-1' });
  await flush();
  assert.equal(lovely.disabled, false, 'option inputs unlock after the operation');
  assert.equal(install.disabled, true, 'no checked mods disables the idle install button');
});

test('destroy closes an open approval prompt and ignores a late Allow', async () => {
  installDom();
  let runs = 0;
  installWindow({
    invoke: async (command) => {
      if (command === 'install_collection') {
        runs += 1;
        throw {
          code: 'APPROVAL_REQUIRED',
          approval: { nativeInjector: true, executables: [], complete: true },
        };
      }
      return {};
    },
  });
  const sheet = createSuggestionSheet(SUGGESTION, CTX, {
    hooks: {},
    launchUndo: null,
    onAnswered: async () => {},
  });
  document.body.append(sheet.element);
  findByTestId(sheet.element, 'suggestion-install').click();
  await flush();
  const allow = findByTestId(document.body, 'ask-allow');
  assert.ok(allow, 'the native-code refusal opens an approval prompt');
  sheet.destroy();
  assert.equal(findByTestId(document.body, 'ask-allow'), null, 'destroy closes the prompt');
  allow.click();
  await flush();
  assert.equal(runs, 1, 'a late Allow starts no install');
});
