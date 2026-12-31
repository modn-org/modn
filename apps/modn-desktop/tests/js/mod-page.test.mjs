import assert from 'node:assert/strict';
import test from 'node:test';

import { createMediaSection } from '../../ui/js/details/media.js';
import { modelOf } from '../../ui/js/details/model.js';
import {
  deferred,
  findAllByClass,
  findByTestId,
  fire,
  flush,
  installDom,
  installWindow,
  lastToast,
} from './support/fake-dom.mjs';
import { CTX, ENTRY, PACKAGE, page } from './support/mod-page.mjs';

const FULL = {
  ...ENTRY,
  summary: 'Adds forty jokers.',
  description: 'A long text.',
  authors: ['Ana', 'Bo'],
  tags: ['ui', 'qol'],
  released_on: '2026-11-14',
  homepage: 'https://example.com/alpha',
};
function facts(root) {
  return Object.fromEntries(
    findAllByClass(root, 'modn-details__fact').map((row) => {
      const [name, detail] = row.children;
      const parts = detail.children.length > 0 ? detail.children : [detail];
      return [name.textContent, parts.map((part) => part.textContent)];
    }),
  );
}

function buttons(root) {
  return findAllByClass(root, 'modn-details__actions')[0]
    .children.map((child) => child.children[0]?.children[0]?.textContent ?? child.textContent);
}

test('a new mod shows every fact that the catalog has', async () => {
  const { root, calls, text } = await page({ entries: [FULL] });
  assert.equal(text('details-summary'), 'Adds forty jokers.');
  const summary = findByTestId(root, 'details-summary');
  assert.ok(summary.classList.contains('modn-muted'), 'a theme styles muted text in the banner');
  assert.equal(text('details-description'), 'A long text.');
  assert.equal(text('details-state'), 'Not installed');
  const { Released, ...others } = facts(root);
  assert.deepEqual(others, {
    Authors: ['Ana, Bo'],
    Version: ['2.0.0'],
    Bucket: ['main'],
    Source: ['GitHub release · ana/alpha'],
    Tags: ['ui', 'qol'],
    Homepage: ['https://example.com/alpha'],
  });
  assert.deepEqual(Released, [new Date(2026, 10, 14).toLocaleDateString()]);
  assert.equal(
    findAllByClass(root, 'modn-tag')[0].href,
    '#/game/demo/browse?path=C%3A%2Fgame&tag=ui',
  );
  assert.deepEqual(buttons(root), ['Install', 'Adopt existing files']);

  findByTestId(root, 'details-homepage').click();
  await flush();
  assert.deepEqual(calls.at(-1), {
    command: 'open_link',
    args: { url: 'https://example.com/alpha' },
  });
});

test('a mod without images, summary or author still gives a complete page', async () => {
  const { root, text } = await page({ entries: [ENTRY] });
  assert.equal(findByTestId(root, 'details-summary').hidden, true);
  assert.equal(text('details-description'), 'Available from the main bucket via GitHub release.');
  assert.equal(text('media-stage'), 'AK');
  assert.equal(findByTestId(root, 'show-media').hidden, true);
  assert.deepEqual(Object.keys(facts(root)), ['Version', 'Bucket', 'Source']);
  assert.deepEqual(buttons(root), ['Install', 'Adopt existing files']);
});

test('an installed mod that left the catalog still opens and uninstalls', async () => {
  const { root, text } = await page({
    entries: [{ ...ENTRY, bucket: 'other' }],
    packages: [{ ...PACKAGE, source: { kind: 'https', url: 'https://example.com/a.zip' } }],
  });
  assert.equal(text('details-state'), 'Installed 1.0.0');
  assert.equal(text('details-description'), 'This mod is not in the bucket catalog.');
  assert.deepEqual(facts(root), {
    Version: ['1.0.0'],
    Bucket: ['main'],
    Source: ['Direct download · example.com'],
  });
  assert.deepEqual(buttons(root), ['Uninstall', 'Disable', 'Pin']);
});

test('each state has one main action, and a pin stops the update', async () => {
  const update = await page({ entries: [ENTRY], packages: [PACKAGE] });
  assert.equal(update.text('details-state'), 'Installed 1.0.0 · Update to 2.0.0 available');
  assert.deepEqual(buttons(update.root), ['Update', 'Disable', 'Pin']);

  const pinned = await page({ entries: [ENTRY], packages: [{ ...PACKAGE, pinned: true }] });
  assert.equal(
    pinned.text('details-state'),
    'Installed 1.0.0 · Pinned · Update to 2.0.0 available',
  );
  assert.deepEqual(buttons(pinned.root), ['Uninstall', 'Disable', 'Unpin']);
});

test('a mod that the profile does not use says so and can be enabled', async () => {
  const { root, text, calls } = await page({
    entries: [ENTRY],
    packages: [{ ...PACKAGE, version: ENTRY.version, archive_blake3: ENTRY.blake3, enabled: false }],
  });
  assert.equal(text('details-state'), 'Installed 2.0.0 · Disabled');
  assert.deepEqual(buttons(root), ['Uninstall', 'Enable', 'Pin']);
  findByTestId(root, 'mod-enable').click();
  await flush();
  const { args } = calls.find(({ command }) => command === 'enable_mod');
  assert.equal(args.packageId, PACKAGE.id);
});

test('a mod that the user keeps on stays as it was, without a message', async () => {
  const installed = { ...PACKAGE, version: ENTRY.version, archive_blake3: ENTRY.blake3 };
  const { root, text, calls } = await page({
    entries: [ENTRY],
    packages: [installed],
    answers: {
      disable_mod: () => {
        document.activeElement.blur();
        return null;
      },
    },
  });
  const shown = lastToast();
  const button = findByTestId(root, 'mod-disable');
  button.focus();
  button.click();
  await flush();
  const { command, args } = calls.at(-1);
  assert.deepEqual([command, args.packageId, args.name], ['disable_mod', PACKAGE.id, ENTRY.name]);
  assert.equal(lastToast(), shown);
  assert.equal(document.activeElement, button);
  assert.equal(text('details-state'), 'Installed 2.0.0');
  assert.equal(findByTestId(root, 'mod-disable').disabled, false);
});

test('only the release of its own bucket updates an installed mod', () => {
  const other = { ...ENTRY, bucket: 'other', version: '9.0.0' };
  assert.equal(modelOf('alpha', [other, ENTRY], [PACKAGE]).entry, ENTRY);
  const archive = { id: 'alpha', version: '1.0.0', catalog: null };
  const own = modelOf('alpha', [ENTRY], [archive]);
  assert.equal(own.installed, archive, 'an own archive without a mod ID opens by its package ID');
  assert.equal(own.hasUpdate, false, 'no bucket updates an own archive');
  assert.equal(modelOf('alpha', [ENTRY], [archive, PACKAGE]).installed, PACKAGE);
});

test('an update is another archive or commit, and not another version label', () => {
  const git = (commit, repository = 'ana/alpha') => ({ kind: 'git', repository, commit });
  const fromGit = { ...PACKAGE, source: git('c1') };
  for (const [entry, installed, expected] of [
    [ENTRY, { ...PACKAGE, archive_blake3: 'new' }, false],
    [{ ...ENTRY, version: '1.0.0' }, PACKAGE, true],
    [{ ...ENTRY, sources: [git('c1')] }, fromGit, false],
    [{ ...ENTRY, sources: [git('c2')] }, fromGit, true],
    [{ ...ENTRY, sources: [...ENTRY.sources, git('c1')] }, fromGit, false],
    [ENTRY, fromGit, true],
  ]) {
    assert.equal(modelOf('alpha', [entry], [installed]).hasUpdate, expected);
  }
});

test('the menu holds the diagnostics commands and works with the keyboard', async () => {
  const { root, calls } = await page({ entries: [ENTRY] });
  const more = findByTestId(root, 'details-more');
  const menu = findByTestId(root, 'details-menu');
  assert.equal(menu.hidden, true);

  more.click();
  assert.equal(more.getAttribute('aria-expanded'), 'true');
  const [copy, log] = menu.children;
  assert.equal(document.activeElement, copy);
  const press = (key) => fire(menu, 'keydown', { key, preventDefault() {} });
  press('ArrowDown');
  assert.equal(document.activeElement, log);
  press('ArrowDown');
  assert.equal(document.activeElement, copy, 'the last item goes on to the first');
  press('End');
  assert.equal(document.activeElement, log);

  log.click();
  await flush();
  assert.equal(calls.at(-1).command, 'open_log_folder');
  assert.equal(menu.hidden, true);
  assert.equal(document.activeElement, more);

  more.click();
  press('Tab');
  assert.equal(menu.hidden, true);
});

test('a homepage with other letters goes out as a plain address', async () => {
  const { root, calls } = await page({ entries: [{ ...FULL, homepage: 'https://example.com/mäd' }] });
  findByTestId(root, 'details-homepage').click();
  await flush();
  assert.equal(calls.at(-1).args.url, 'https://example.com/m%C3%A4d');
});

test('the menu closes when the page reloads or goes away', async () => {
  const { root, controller } = await page({ entries: [ENTRY], packages: [PACKAGE] });
  const open = () => {
    findByTestId(root, 'details-more').click();
    return findByTestId(root, 'details-menu');
  };
  const before = open();
  findByTestId(root, 'tile-pin').click();
  await flush();
  assert.equal(before.hidden, true);
  const after = open();
  assert.notEqual(after, before);
  controller.abort();
  assert.equal(after.hidden, true);
});

for (const [name, testId] of [['Pin', 'tile-pin'], ['Disable', 'mod-disable']]) {
  test(`${name} keeps the focus on its own button`, async () => {
    const { root } = await page({ entries: [ENTRY], packages: [PACKAGE] });
    const button = findByTestId(root, testId);
    button.focus();
    button.click();
    await flush();
    assert.notEqual(findByTestId(root, testId), button);
    assert.equal(document.activeElement, findByTestId(root, testId));
  });
}

test('Pin and Disable wait for the main action, so the action keeps its Cancel', async () => {
  const update = deferred();
  const { root, calls } = await page({
    entries: [ENTRY],
    packages: [PACKAGE],
    answers: { update: () => update.promise },
  });
  const pin = findByTestId(root, 'tile-pin');
  const action = findByTestId(root, 'op-button');
  action.click();
  await flush();
  assert.equal(action.dataset.state, 'running');
  assert.equal(pin.disabled, true);
  assert.equal(findByTestId(root, 'mod-disable').disabled, true);

  update.reject({ code: 'CONFLICT' });
  await flush();
  assert.equal(findByTestId(root, 'op-button'), action, 'the reason of the refusal stays');
  assert.equal(action.dataset.state, 'blocked');
  assert.equal(pin.disabled, false);
  assert.equal(findByTestId(root, 'mod-disable').disabled, false);
  assert.equal(calls.some(({ command }) => command === 'set_pin'), false);
});

const INSTALLED_ONCE = [
  { id: 'op-1', kind: 'install', installation: 'C:/game', packages: [{ mod_id: 'alpha' }] },
];

async function undoOf(root) {
  findByTestId(root, 'tab-history').click();
  await flush();
  return findAllByClass(root, 'modn-history__entry')[0].children[1].children[0];
}

test('an undo from the history blocks Pin and then reloads the page', async () => {
  const undone = deferred();
  const { root } = await page({
    entries: [ENTRY],
    packages: [PACKAGE],
    answers: { undo: () => undone.promise, history: INSTALLED_ONCE },
  });
  const pin = findByTestId(root, 'tile-pin');
  (await undoOf(root)).click();
  await flush();
  assert.equal(pin.disabled, true);
  undone.resolve({});
  await flush();
  assert.notEqual(findByTestId(root, 'tile-pin'), pin);
});

test('a write that ends beside a running one does not reload the page', async () => {
  const waits = { set_pin: deferred(), update: deferred(), undo: deferred() };
  const { root } = await page({
    entries: [ENTRY],
    packages: [PACKAGE],
    answers: {
      ...Object.fromEntries(
        Object.entries(waits).map(([command, { promise }]) => [command, () => promise]),
      ),
      history: INSTALLED_ONCE,
    },
  });
  const undoButton = await undoOf(root);
  findByTestId(root, 'tile-pin').click();
  undoButton.click();
  const action = findByTestId(root, 'op-button');
  action.click();
  await flush();
  waits.set_pin.resolve({});
  waits.undo.resolve({});
  await flush();
  assert.equal(findByTestId(root, 'op-button'), action);
  assert.equal(action.dataset.state, 'running');

  waits.update.resolve({});
  await flush();
  assert.notEqual(findByTestId(root, 'op-button'), action, 'the last write reloads the page');
});

async function media({ count, automatic, files = [], first = [], settled = true }) {
  installDom();
  const calls = [];
  installWindow({
    invoke: async (command, args) => {
      calls.push({ command, args });
      const answers = {
        auto_images: { enabled: automatic },
        load_thumbnails: first,
        load_media: files,
      };
      const answer = answers[command] ?? {};
      return typeof answer === 'function' ? answer(args) : answer;
    },
  });
  const section = createMediaSection(CTX);
  document.body.append(section.element);
  const entry = { ...ENTRY, media: Array.from({ length: count }, () => ({})) };
  const shown = section.show(entry, 'Alpha Kit');
  await (settled ? shown : flush());
  const find = (id) => findByTestId(section.element, id);
  return {
    section,
    entry,
    find,
    calls,
    commands: () => calls.map((call) => call.command),
    stage: () => find('media-stage').children[0],
  };
}

const FILES = ['one', 'two', 'three'].map((src, index) => ({ index, src }));

test('the first image shows without a click, and the other ones wait for the user', async () => {
  const { calls, find, stage, commands } = await media({
    count: 3,
    automatic: true,
    first: [{ bucket: 'main', modId: 'alpha', src: 'one' }],
    files: FILES,
  });
  assert.equal(stage().src, 'one');
  assert.deepEqual(commands(), ['auto_images', 'load_thumbnails']);
  const show = find('show-media');
  assert.equal(show.textContent, 'Show all 3 images');
  assert.equal(show.hidden, false);

  assert.deepEqual(calls[1].args.mods, [{ bucket: 'main', modId: 'alpha' }]);

  show.focus();
  show.click();
  await flush();
  assert.deepEqual(calls.at(-1).args, { gameId: 'demo', bucket: 'main', modId: 'alpha' });
  const thumbs = find('media-gallery').children;
  assert.equal(show.hidden, true);
  assert.equal(document.activeElement, thumbs[0], 'the focus does not fall out of the gallery');
  assert.deepEqual(
    thumbs.map((thumb) => thumb.getAttribute('aria-label')),
    ['Show image 1 of 3', 'Show image 2 of 3', 'Show image 3 of 3'],
  );
  thumbs[2].click();
  assert.equal(stage().src, 'three');
  assert.equal(stage().alt, 'Alpha Kit, image 3 of 3');
  assert.deepEqual(thumbs.map((thumb) => thumb.getAttribute('aria-current')), ['false', 'false', 'true']);
});

test('no image loads without a click while automatic images are off', async () => {
  const { find, stage, commands } = await media({ count: 1, automatic: false, files: FILES.slice(0, 1) });
  assert.deepEqual(commands(), ['auto_images']);
  assert.equal(stage().textContent, 'AK');
  assert.equal(find('show-media').hidden, false);
  find('show-media').click();
  await flush();
  assert.equal(stage().src, 'one');
  assert.equal(find('media-gallery').hidden, true, 'one image needs no choice');
});

test('an empty or broken image answer keeps the initials and says why', async () => {
  const empty = await media({ count: 1, automatic: false });
  empty.find('show-media').click();
  await flush();
  assert.equal(empty.stage().textContent, 'AK');
  assert.equal(empty.find('show-media').hidden, true);
  assert.match(empty.find('media-note').textContent, /No images available/);

  const broken = await media({
    count: 1,
    automatic: true,
    first: [{ bucket: 'main', modId: 'alpha', src: 'one' }],
  });
  assert.equal(broken.find('show-media').hidden, true, 'the only image is in place');
  fire(broken.stage(), 'error');
  assert.equal(broken.stage().textContent, 'AK');
  assert.match(broken.find('media-note').textContent, /could not show this image/);
});

test('a refresh of the same release keeps the chosen image', async () => {
  const { section, entry, find, stage } = await media({ count: 3, automatic: false, files: FILES });
  find('show-media').click();
  await flush();
  find('media-gallery').children[1].click();
  await section.show({ ...entry }, 'Alpha Kit');
  assert.equal(stage().src, 'two');
});

const OTHER = { bucket: 'main', media: [{ url: 'other' }] };
const GIT = { bucket: 'main', media: [{ url: 'one' }] };

test('another release shows its own pictures and offers them again', async () => {
  const { section, find, stage } = await media({ count: 3, automatic: false, files: FILES });
  find('show-media').click();
  await flush();
  assert.equal(stage().src, 'one');
  await section.show(OTHER, 'Alpha Kit');
  assert.equal(stage().textContent, 'AK');
  assert.equal(find('show-media').hidden, false);
  assert.equal(find('show-media').disabled, false);
});

test('a release without a hash, or of another bucket, also shows its own pictures', async () => {
  const { section, find, stage } = await media({ count: 3, automatic: false, files: FILES });
  for (const next of [GIT, OTHER, { ...OTHER, bucket: 'other' }]) {
    find('show-media').click();
    await flush();
    assert.equal(stage().src, 'one');
    await section.show(next, 'Alpha Kit');
    assert.equal(stage().textContent, 'AK');
  }
});

test('a first picture that arrives late does not replace the one of a newer release', async () => {
  const late = deferred();
  const { section, stage } = await media({
    count: 1,
    automatic: true,
    first: () => late.promise,
    settled: false,
  });
  await section.show(null, 'Alpha Kit');
  late.resolve([{ src: 'one' }]);
  await flush();
  assert.equal(stage().textContent, 'AK');
});

test('pictures that arrive late do not replace the ones of a newer release', async () => {
  const late = deferred();
  const { section, find, stage } = await media({
    count: 3,
    automatic: false,
    files: () => late.promise,
  });
  find('show-media').click();
  await section.show(OTHER, 'Alpha Kit');
  late.resolve(FILES);
  await flush();
  assert.equal(stage().textContent, 'AK');
  assert.equal(find('media-gallery').hidden, true);
  assert.equal(find('show-media').hidden, false);
});

test('the download of the first picture stops when the page goes away', async () => {
  const { section, calls } = await media({
    count: 1,
    automatic: true,
    first: () => new Promise(() => {}),
    settled: false,
  });
  const { batchId } = calls.at(-1).args;
  section.destroy();
  await flush();
  assert.deepEqual(calls.at(-1), { command: 'cancel_thumbnails', args: { batchId } });
});

test('a newer release stops the download for the older one', async () => {
  const { section, commands } = await media({
    count: 1,
    automatic: true,
    first: () => new Promise(() => {}),
    settled: false,
  });
  void section.show(OTHER, 'Alpha Kit');
  await flush();
  assert.deepEqual(commands().slice(1), [
    'load_thumbnails',
    'cancel_thumbnails',
    'auto_images',
    'load_thumbnails',
  ]);
});

test('the page stops its picture download when the user leaves', async () => {
  const { calls, controller } = await page({
    entries: [{ ...ENTRY, media: [{}] }],
    answers: { auto_images: { enabled: true }, load_thumbnails: () => new Promise(() => {}) },
  });
  controller.abort();
  await flush();
  assert.equal(calls.at(-1).command, 'cancel_thumbnails');
});
