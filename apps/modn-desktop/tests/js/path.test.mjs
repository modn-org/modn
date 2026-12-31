import assert from 'node:assert/strict';
import test from 'node:test';

import { buildCard } from '../../ui/js/home/card.js';
import { displayPath, visibleName } from '../../ui/js/path.js';
import {
  findAllByClass,
  findByTestId,
  installDom,
} from './support/fake-dom.mjs';

const VERBATIM =
  '\\\\?\\C:\\Program Files (x86)\\Steam\\steamapps\\common\\Balatro';
const PLAIN = 'C:\\Program Files (x86)\\Steam\\steamapps\\common\\Balatro';

test('displayPath drops the Windows verbatim prefix', () => {
  assert.equal(displayPath(VERBATIM), PLAIN);
  assert.equal(
    displayPath('\\\\?\\UNC\\server\\share\\game'),
    '\\\\server\\share\\game',
  );
  assert.equal(displayPath(PLAIN), PLAIN);
  assert.equal(displayPath(undefined), '');
});

test('visibleName writes out what a reader cannot see', () => {
  assert.equal(visibleName('Extra Slots/模组.dll'), 'Extra Slots/模组.dll');
  for (const [hidden, code] of [
    ['\u202E', '202E'], ['\u0007', '0007'], ['\u3164', '3164'], ['\u2800', '2800'],
    ['\u00A0', '00A0'], ['\u034F', '034F'], ['\uFE0F', 'FE0F'], ['\u{E0041}', 'E0041'],
  ]) {
    assert.equal(visibleName(`a${hidden}.exe`), `a<U+${code}>.exe`);
  }
  assert.equal(visibleName(undefined), '');
});

test('a detected card shows and announces a path without the prefix', () => {
  installDom();
  const card = buildCard(
    { gameId: 'balatro', path: VERBATIM, state: 'detected', store: 'steam' },
    { open() {}, activate() {}, remove() {} },
  );

  const shown = findAllByClass(card, 'modn-game-card__path');
  assert.equal(shown.length, 1);
  assert.equal(shown[0].textContent, PLAIN);
  assert.equal(card.getAttribute('aria-label'), `Add Balatro at ${PLAIN} to Modn`);
  assert.equal(card.dataset.path, VERBATIM);
});

test('a registered card keeps the canonical path for its remove action', () => {
  installDom();
  const card = buildCard(
    {
      gameId: 'balatro',
      path: VERBATIM,
      state: 'registered',
      store: 'steam',
      canRemove: true,
    },
    { open() {}, activate() {}, remove() {} },
  );

  const remove = findByTestId(card, 'game-card-remove');
  assert.equal(remove.dataset.path, VERBATIM);
  assert.equal(
    remove.getAttribute('aria-label'),
    `Remove Balatro at ${PLAIN} from Modn`,
  );
});
