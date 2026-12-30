import assert from 'node:assert/strict';
import test from 'node:test';

import { findingText } from '../../ui/js/library/health-text.js';
import { resultOf } from '../../ui/js/library/health.js';
import { browseAnswer } from './support/browse-answer.mjs';
import { deferred, findAllByClass, findByTestId, flush, lastToast } from './support/fake-dom.mjs';
import { mountGame } from './support/game-view.mjs';

const MODS = [{ id: 'alpha', bucket: 'main', name: 'Alpha', version: '1.0' }];
const PACKAGES = [
  { id: 'p-alpha', version: '1.0', enabled: true, catalog: { bucket: 'main', mod_id: 'alpha' } },
];
const finding = (severity, code, pkg = null, files = pkg ? 1 : 0) => ({
  severity,
  code,
  package: pkg,
  files,
});
const MISSING = finding('problem', 'OWNED_FILE_MISSING', 'p-alpha', 2);
const LOVELY = finding('warning', 'LOVELY_MISSING');
const PRESENT = finding('info', 'LOVELY_PRESENT');

async function open(check, { answers = {}, packages = PACKAGES, mods = MODS } = {}) {
  const view = await mountGame({ mods, packages, answers: { check_health: check, ...answers } });
  await flush();
  await flush();
  const button = findByTestId(view.root, 'library-health');
  const panel = findByTestId(view.root, 'health-panel');
  const checks = () => view.calls.filter(({ command }) => command === 'check_health');
  return { ...view, button, panel, checks };
}

test('a healthy game says so beside Play and has no list', async () => {
  const { button, panel, checks, root } = await open(() => ({ findings: [] }));
  assert.equal(button.textContent, 'No problems found');
  assert.equal(button.dataset.state, 'ok');
  assert.equal(button.parentNode, findByTestId(root, 'library-play').parentNode);
  assert.deepEqual(checks()[0].args, { gameId: 'demo', path: 'C:/game' });
  assert.equal(panel.hidden, true);
  button.click();
  assert.equal(panel.hidden, false);
  assert.equal(button.getAttribute('aria-expanded'), 'true');
  assert.equal(button.getAttribute('aria-controls'), panel.id);
  assert.equal(button.getAttribute('aria-label'), 'Game check: No problems found');
  const [title] = findAllByClass(panel, 'modn-health__title');
  assert.equal(panel.getAttribute('aria-labelledby'), title.id);
  assert.equal(title.textContent, 'Game check');
  const [status] = findAllByClass(panel, 'modn-status');
  assert.equal(status.getAttribute('role'), 'status');
  assert.equal(status.textContent, 'No problems found.');
  assert.equal(findAllByClass(panel, 'modn-health__list').length, 0);
  button.click();
  assert.equal(panel.hidden, true);
});

test('the panel groups the findings and names the mod', async () => {
  const { button, panel } = await open(() => ({ findings: [MISSING, LOVELY, PRESENT] }));
  assert.equal(button.textContent, '1 problem, 1 warning');
  assert.equal(button.dataset.state, 'problem');
  const group = (severity) => findByTestId(panel, `health-${severity}`).textContent;
  assert.equal(group('problem'), 'Alpha2 files are missing from the game.Repair');
  assert.match(group('warning'), /^Lovely is missing/);
  assert.equal(group('info'), 'Lovely is installed.');
  assert.deepEqual(
    findAllByClass(panel, 'modn-health__heading').map((heading) => heading.textContent),
    ['Problems', 'Warnings', 'Information'],
  );
});

test('a mod whose name does not load shows its ID', async () => {
  const { button, panel } = await open(() => ({ findings: [MISSING] }), {
    answers: {
      browse: ({ filters }) => {
        if (filters.pageSize === 100) {
          throw { code: 'STATE_ERROR', message: 'raw CLI text' };
        }
        return browseAnswer(MODS, PACKAGES, filters);
      },
    },
  });
  assert.equal(button.textContent, '1 problem');
  assert.match(findByTestId(panel, 'health-problem').textContent, /^p-alpha2 files are missing/);
});

test('information alone is no problem', () => {
  assert.deepEqual(resultOf([PRESENT]), { text: 'No problems found', level: 'ok' });
  assert.deepEqual(resultOf([LOVELY, LOVELY]), { text: '2 warnings', level: 'warning' });
});

test('a failed check says so, and Play and the page stay usable', async () => {
  const { button, panel, root } = await open(() => {
    throw { code: 'DOCTOR_FAILED', message: 'raw CLI text' };
  });
  assert.equal(button.textContent, 'Check failed');
  assert.match(panel.textContent, /The check did not finish\. Modn could not read diagnostics\./);
  assert.doesNotMatch(root.textContent, /raw CLI text/);
  assert.equal(findByTestId(root, 'library-play').disabled, false);
  assert.equal(findByTestId(root, 'library-status').textContent, '');
});

test('a failed check removes the findings of the check before it', async () => {
  let failed = false;
  const { button, panel } = await open(() => {
    if (failed) {
      throw { code: 'DOCTOR_FAILED', message: 'raw CLI text' };
    }
    return { findings: [MISSING] };
  });
  assert.equal(findAllByClass(panel, 'modn-health__list').length, 1);
  failed = true;
  findByTestId(panel, 'health-again').click();
  await flush();
  assert.equal(button.textContent, 'Check failed');
  assert.equal(findAllByClass(panel, 'modn-health__list').length, 0);
  failed = false;
  findByTestId(panel, 'health-again').click();
  await flush();
  await flush();
  assert.equal(button.textContent, '1 problem', 'a check after a failed one runs');
});

test('a running check blocks nothing, and changes during it need one more check', async () => {
  const answers = [deferred(), deferred(), deferred()];
  let asked = 0;
  const { button, panel, root, checks } = await open(() => answers[asked++].promise);
  assert.equal(button.textContent, 'Checking…');
  assert.equal(button.disabled, false);
  assert.equal(findByTestId(root, 'library-play').disabled, false);
  assert.ok(findByTestId(root, 'library-summary').children.length > 0);
  const again = findByTestId(panel, 'health-again');
  again.click();
  again.click();
  await flush();
  assert.equal(checks().length, 1);
  answers[0].resolve({ findings: [MISSING] });
  await flush();
  assert.equal(checks().length, 2);
  assert.equal(button.textContent, 'Checking…', 'an old result is not shown');
  answers[1].resolve({ findings: [] });
  await flush();
  assert.equal(button.textContent, 'No problems found');
  assert.equal(checks().length, 2);
});

test('an operation starts a new check, and a closed view shows no result', async () => {
  let answer = { findings: [MISSING] };
  const { button, root, checks, controller } = await open(() => answer);
  answer = { findings: [] };
  window.location.hash = '#/game/demo/browse?path=C%3A%2Fgame';
  await flush();
  assert.equal(checks().length, 1, 'another page of the game needs no new check');
  findByTestId(root, 'tile-pin').click();
  await flush();
  await flush();
  await flush();
  assert.equal(checks().length, 2);
  assert.equal(button.textContent, 'No problems found');

  const late = deferred();
  answer = late.promise;
  findByTestId(root, 'health-again').click();
  controller.abort();
  late.resolve({ findings: [MISSING] });
  await flush();
  assert.equal(button.textContent, 'Checking…');
});

test('Copy diagnostics copies the report of the open game', async () => {
  const { panel, calls } = await open(() => ({ findings: [] }));
  findByTestId(panel, 'health-copy').click();
  await flush();
  const { args } = calls.find(({ command }) => command === 'copy_diagnostics');
  assert.deepEqual([args.gameId, args.path], ['demo', 'C:/game']);
  assert.match(lastToast().textContent, /Diagnostics copied/);
});

test('Copy diagnostics is off while it runs, then on again with the keyboard focus', async () => {
  let copied = deferred();
  const { panel } = await open(() => ({ findings: [] }), {
    answers: { copy_diagnostics: () => copied.promise },
  });
  const copy = findByTestId(panel, 'health-copy');
  const start = () => {
    copy.focus();
    copy.click();
    assert.equal(copy.disabled, true);
    copy.blur();
  };
  start();
  copied.resolve({});
  await flush();
  assert.equal(copy.disabled, false);
  assert.equal(document.activeElement, copy);

  copied = deferred();
  start();
  const again = findByTestId(panel, 'health-again');
  again.focus();
  copied.reject({ code: 'DOCTOR_FAILED', message: 'raw CLI text' });
  await flush();
  assert.equal(copy.disabled, false);
  assert.equal(document.activeElement, again, 'a focus that the user moved stays');
});

test('every known code has its own text, and an unknown code never shows raw text', () => {
  assert.equal(findingText(finding('problem', 'OWNED_FILE_MODIFIED', 'p')), '1 file changed after Modn wrote it.');
  assert.equal(
    findingText(finding('warning', 'SHADOWED_CLAIM_UNRECOVERABLE', 'p', 3)),
    'Another mod covers 3 files, and Modn has no good archive to bring them back.',
  );
  const modCodes = `OWNED_FILE_MISSING OWNED_FILE_MODIFIED OWNED_FILE_UNSAFE OWNED_FILE_UNREADABLE
    WINNER_MISMATCH REQUIRED_PACKAGE_OFF SHADOWED_CLAIM_UNRECOVERABLE
    OTHER_PROFILE_ARCHIVE_MISSING`;
  const gameCodes = `ARCHIVEXL_NOT_INSTALLED CET_NOT_INSTALLED CODEWARE_NOT_INSTALLED
    CONTENT_ROOT_LINKED CONTENT_ROOT_MISSING CONTENT_ROOT_MOVED CONTENT_ROOT_NOT_DIRECTORY
    CONTENT_ROOT_UNAVAILABLE CONTENT_ROOT_UNDECLARED GENERATED_FILE_DRIFT
    INPUT_LOADER_NOT_INSTALLED LOVELY_LEGACY LOVELY_MISSING LOVELY_PRESENT
    MODULE_HIDDEN_BY_OFFICIAL MODULE_POLICY_ERROR MODULE_SOURCE_UNTRUSTED RED4EXT_NOT_INSTALLED
    REDMOD_CONTENT_WITHOUT_TOOLS REDMOD_NOT_FOUND REDSCRIPT_NOT_INSTALLED
    SCAN_IGNORED_GENERATED_LOG SCAN_INCOMPLETE SCAN_UNREADABLE_ENTRY SCAN_UNSAFE_ENTRY
    TWEAKXL_NOT_INSTALLED UNMANAGED_CONTENT`;
  const texts = `${modCodes} ${gameCodes}`
    .split(/\s+/)
    .map((code) => findingText(finding('warning', code, null, 1)));
  assert.equal(new Set(texts).size, 35);
  assert.ok(texts.every((text) => text.endsWith('.') && !/cannot explain|undefined/.test(text)));
  for (const code of ['NEW_CODE', 'constructor', 'toString']) {
    assert.match(findingText(finding('warning', code)), /cannot explain/);
  }
});
