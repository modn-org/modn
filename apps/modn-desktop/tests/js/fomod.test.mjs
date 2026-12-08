import assert from 'node:assert/strict';
import test from 'node:test';

import { createFomodSheet } from '../../ui/js/library/fomod.js';
import {
  defaultChoices,
  problems,
  selectionsDocument,
  walk,
} from '../../ui/js/library/fomod-rules.js';
import {
  deferred,
  findByTestId,
  flush,
  installDom,
  installWindow,
} from './support/fake-dom.mjs';

const SCHEMA = {
  installer: 'fomod/ModuleConfig.xml',
  steps: [
    {
      name: 'Main',
      visible: null,
      groups: [
        {
          name: 'Size',
          rule: 'exactly_one',
          options: [
            {
              name: 'Small',
              default_type: 'optional',
              type_patterns: [],
              flags: [{ name: 'size', value: 'small' }],
            },
            {
              name: 'Large',
              default_type: 'recommended',
              type_patterns: [],
              flags: [{ name: 'size', value: 'large' }],
            },
          ],
        },
      ],
    },
    {
      name: 'Patches',
      visible: { flag: { name: 'size', value: 'small' } },
      groups: [
        {
          name: 'Patch',
          rule: 'at_least_one',
          options: [
            {
              name: 'Fix',
              default_type: 'optional',
              type_patterns: [
                { condition: { flag: { name: 'size', value: 'large' } }, type: 'not_usable' },
              ],
              flags: [],
            },
          ],
        },
      ],
    },
  ],
  defaults: [{ step: 'Main', group: 'Size', plugins: ['Large'] }],
  defaults_error: null,
};

function change(input, checked) {
  input.checked = checked;
  for (const listener of input.listeners.get('change') || []) {
    listener.call(input, { type: 'change', target: input });
  }
}

test('the defaults hide a step whose flag no earlier choice sets', () => {
  const steps = walk(SCHEMA, defaultChoices(SCHEMA));
  assert.deepEqual(
    steps.map((step) => [step.name, step.visible]),
    [
      ['Main', true],
      ['Patches', false],
    ],
  );
  assert.deepEqual(problems(steps), []);
  assert.deepEqual(selectionsDocument(steps), { steps: { Main: { Size: ['Large'] } } });
});

test('a choice that shows a step makes that step follow its group rule', () => {
  const choices = defaultChoices(SCHEMA);
  choices.set('Main\u0000Size', new Set(['Small']));
  const steps = walk(SCHEMA, choices);
  assert.equal(steps[1].visible, true);
  assert.deepEqual(problems(steps), ['Patches / Patch needs at least one option']);
  choices.set('Patches\u0000Patch', new Set(['Fix']));
  assert.deepEqual(problems(walk(SCHEMA, choices)), []);
  choices.set('Main\u0000Size', new Set(['Small', 'Large']));
  assert.deepEqual(problems(walk(SCHEMA, choices)), ['Main / Size needs exactly one option']);
});

test('an option that a pattern makes not usable cannot be chosen', () => {
  const choices = defaultChoices(SCHEMA);
  choices.set('Patches\u0000Patch', new Set(['Fix']));
  const steps = walk(SCHEMA, choices);
  assert.equal(steps[1].groups[0].options[0].type, 'not_usable');
});

function sheet() {
  installDom();
  const calls = [];
  installWindow({
    invoke: async (command, args) => {
      calls.push({ command, args });
      return {};
    },
  });
  let done = 0;
  const ctx = { gameId: 'demo', path: 'C:/game' };
  const node = createFomodSheet(SCHEMA, 'C:/mods/demo.zip', ctx, {
    hooks: {},
    launchUndo: null,
    onDone: async () => {
      done += 1;
    },
  });
  document.body.append(node);
  return { node, calls, done: () => done };
}

test('the wizard refuses an invalid choice before any install starts', async () => {
  const { node, calls } = sheet();
  change(findByTestId(node, 'fomod-option-Main-Size-Small'), true);
  const install = findByTestId(node, 'fomod-install');
  assert.equal(install.disabled, true);
  assert.match(findByTestId(node, 'fomod-problems').textContent, /at least one option/);
  install.click();
  await flush();
  assert.equal(calls.filter((call) => call.command === 'install_fomod').length, 0);
});

test('Install hands the visible choices to the reviewed install', async () => {
  const { node, calls, done } = sheet();
  change(findByTestId(node, 'fomod-option-Main-Size-Small'), true);
  change(findByTestId(node, 'fomod-option-Patches-Patch-Fix'), true);
  const install = findByTestId(node, 'fomod-install');
  assert.equal(install.disabled, false);
  install.click();
  await flush();
  await flush();
  const runs = calls.filter((call) => call.command === 'install_fomod');
  assert.equal(runs.length, 1);
  assert.deepEqual(runs[0].args.selections, {
    steps: { Main: { Size: ['Small'] }, Patches: { Patch: ['Fix'] } },
  });
  assert.equal(runs[0].args.archive, 'C:/mods/demo.zip');
  assert.equal(runs[0].args.gameId, 'demo');
  assert.equal(done(), 1);
});

test('Cancel destroys the operation button and closes the wizard', async () => {
  const { node, calls, done } = sheet();
  assert.ok(findByTestId(node, 'fomod-install'), 'the wizard starts with an install button');
  findByTestId(node, 'fomod-cancel').click();
  await flush();
  assert.equal(done(), 1);
  assert.equal(findByTestId(node, 'fomod-install'), null, 'Cancel destroys the operation button');
  assert.equal(calls.filter((call) => call.command === 'install_fomod').length, 0);
});

test('a running install locks every option and keeps the Cancel button', async () => {
  installDom();
  const writing = deferred();
  installWindow({
    invoke: async (command) => {
      if (command === 'install_fomod') {
        return writing.promise;
      }
      return {};
    },
  });
  const node = createFomodSheet(SCHEMA, 'C:/mods/demo.zip', { gameId: 'demo', path: 'C:/game' }, {
    hooks: {},
    launchUndo: null,
    onDone: async () => {},
  });
  document.body.append(node);
  change(findByTestId(node, 'fomod-option-Main-Size-Small'), true);
  change(findByTestId(node, 'fomod-option-Patches-Patch-Fix'), true);
  const install = findByTestId(node, 'fomod-install');
  install.click();
  await flush();
  assert.equal(install.dataset.state, 'running');
  assert.equal(
    findByTestId(node, 'fomod-option-Main-Size-Small').disabled,
    true,
    'options lock during the operation',
  );
  assert.equal(install.disabled, false);
  writing.resolve({ operationId: 'op-1' });
  await flush();
  assert.equal(
    findByTestId(node, 'fomod-option-Main-Size-Small').disabled,
    false,
    'options unlock after the operation',
  );
});

test('Cancel stays disabled while an install runs and closes the wizard after it settles', async () => {
  installDom();
  const writing = deferred();
  installWindow({
    invoke: async (command) => {
      if (command === 'install_fomod') {
        return writing.promise;
      }
      return {};
    },
  });
  let done = 0;
  const node = createFomodSheet(SCHEMA, 'C:/mods/demo.zip', { gameId: 'demo', path: 'C:/game' }, {
    hooks: {},
    launchUndo: null,
    onDone: async () => {
      done += 1;
    },
  });
  document.body.append(node);
  change(findByTestId(node, 'fomod-option-Main-Size-Small'), true);
  change(findByTestId(node, 'fomod-option-Patches-Patch-Fix'), true);
  const cancel = findByTestId(node, 'fomod-cancel');
  findByTestId(node, 'fomod-install').click();
  await flush();
  assert.equal(cancel.disabled, true, 'Cancel cannot hide an active install');
  cancel.click();
  await flush();
  assert.equal(done, 0, 'a disabled Cancel leaves the sheet open');
  assert.ok(findByTestId(node, 'fomod-install'), 'the operation button survives the Cancel click');
  writing.resolve({ operationId: 'op-1' });
  await flush();
  assert.equal(cancel.disabled, false, 'Cancel returns after the install settles');
  assert.equal(done, 1, 'the settled install reports done once');
  cancel.click();
  await flush();
  assert.equal(done, 2, 'Cancel closes the wizard after the install settled');
});
