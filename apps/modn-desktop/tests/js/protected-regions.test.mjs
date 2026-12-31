import assert from 'node:assert/strict';
import test from 'node:test';

import { createPlanReader, createPlanReview } from '../../ui/js/details/plan.js';
import { renderAsk } from '../../ui/js/library/ask.js';
import { openOnlineReview } from '../../ui/js/online/review.js';
import { findAllByClass, findByTestId, flush, installDom, installWindow } from './support/fake-dom.mjs';

const REPORT = {
  plan: {
    operations: [
      { destination: 'C:/game/mods/one.lua', kind: 'write' },
      { destination: 'C:/game/bin/old.dll', kind: 'remove' },
    ],
  },
  approval: {
    required: true,
    uncovered: { native_injector: true, executables: ['C:/game/bin/patch.exe'] },
  },
  blockers: [{ code: 'UNKNOWN_BLOCKER' }],
};

const PERMISSIONS = {
  native: true,
  executables: ['C:/game/bin/patch.exe'],
};

function fire(node, type) {
  for (const listener of [...(node.listeners.get(type) || [])]) {
    listener.call(node, { type, target: node });
  }
}

function classTokens(root) {
  const tokens = [];
  const visit = (node) => {
    const names = node.className.split(/\s+/).filter(Boolean);
    assert.ok(
      names.length > 0,
      `${node.tagName.toLowerCase()} inside the region carries no hook class`,
    );
    for (const name of names) {
      tokens.push([node, name]);
    }
    for (const child of node.children) {
      visit(child);
    }
  };
  visit(root);
  return tokens;
}

function assertOnlyProtected(root, prefix) {
  for (const [node, name] of classTokens(root)) {
    assert.ok(
      name.startsWith(prefix),
      `${node.tagName.toLowerCase()} carries ${name}; a protected region allows only ${prefix}* hooks`,
    );
  }
}

async function renderedPlan() {
  const document = installDom();
  installWindow({
    invoke: async (command) => (command === 'plan_install' ? REPORT : {}),
  });
  const app = document.createElement('div');
  app.className = 'modn-app';
  document.body.append(app);
  const opener = createPlanReview(
    createPlanReader({ gameId: 'game', modId: 'mod', path: 'C:/game' }).read,
  );
  app.append(opener);
  opener.click();
  await flush();
  const prompt = findByTestId(document.body, 'prompt');
  return { document, app, opener, prompt, section: prompt.lastElementChild };
}

test('the install review opens in the prompt layer outside the app', async () => {
  const { document, app, opener, prompt, section } = await renderedPlan();
  assert.equal(opener.getAttribute('data-modn-protected'), null);
  assert.equal(prompt.parentNode, document.body, 'the prompt layer is a child of the body');
  assert.equal(prompt.className, 'modn-prompt');
  assert.equal(prompt.open, true);
  assert.equal(app.contains(section), false, 'the review is not inside .modn-app');
});

test('the install review marks its root and renders only review hooks', async () => {
  const { section } = await renderedPlan();
  assert.equal(section.getAttribute('data-modn-protected'), 'install-review');
  assert.equal(findAllByClass(section, 'modn-review__row').length, 2);
  assert.equal(findAllByClass(section, 'modn-review__blocker').length, 1);
  assert.equal(findAllByClass(section, 'modn-review__status--error').length, 1);
  assertOnlyProtected(section, 'modn-review');
});

test('the online review marks its root and renders only review hooks', () => {
  installDom();
  installWindow();
  const { element: section, close } = openOnlineReview({
    report: {
      packages: [{
        package: 'Team/Boats',
        version: '1.2.0',
        replaced_version: '1.1.0',
        known_blake3: null,
        plugins: ['a.dll'],
        native_libraries: ['b.dll'],
        plan: { ...REPORT.plan, blockers: REPORT.blockers, overrides: [{ destination: 'a', replaced_package: 'b' }] },
      }],
    },
    name: 'Boats',
    site: 'Thunderstore',
    change: 'update',
    target: 'C:/game',
  });
  assert.equal(section.getAttribute('data-modn-protected'), 'install-review');
  assert.equal(findAllByClass(section, 'modn-review__row').length, 3);
  assert.equal(findAllByClass(section, 'modn-review__blocker').length, 1);
  assertOnlyProtected(section, 'modn-review');
  close();
});

test('Close hides the install review', async () => {
  const { prompt, section } = await renderedPlan();
  findByTestId(section, 'details-plan-close').click();
  assert.equal(prompt.open, false);
  assert.equal(prompt.childElementCount, 0);
});

test('the approval ask marks its root and renders only approval hooks', () => {
  const document = installDom();
  installWindow();
  renderAsk(PERMISSIONS, () => {}, () => {});
  const prompt = findByTestId(document.body, 'prompt');
  assert.equal(prompt.parentNode, document.body);
  const ask = prompt.lastElementChild;
  assert.equal(ask.getAttribute('data-modn-protected'), 'approval');
  assert.equal(findAllByClass(ask, 'modn-approval__button').length, 2);
  assert.equal(findAllByClass(ask, 'modn-approval__path').length, 1);
  assertOnlyProtected(ask, 'modn-approval');
});

test('closing the approval prompt without an answer declines', () => {
  const document = installDom();
  installWindow();
  let declined = 0;
  renderAsk(PERMISSIONS, () => {}, () => {
    declined += 1;
  });
  const prompt = findByTestId(document.body, 'prompt');
  prompt.open = false;
  fire(prompt, 'close');
  assert.equal(declined, 1, 'Escape closes the dialog and declines');
  assert.equal(prompt.childElementCount, 0);
});

test('a new prompt replaces the shown one and dismisses it', () => {
  const document = installDom();
  installWindow();
  let firstDeclined = 0;
  renderAsk(PERMISSIONS, () => {}, () => {
    firstDeclined += 1;
  });
  renderAsk({ native: false, executables: ['C:/two.exe'] }, () => {}, () => {});
  const prompt = findByTestId(document.body, 'prompt');
  assert.equal(firstDeclined, 1);
  assert.equal(findAllByClass(prompt, 'modn-approval').length, 1);
  assert.match(prompt.textContent, /two\.exe/);
});
