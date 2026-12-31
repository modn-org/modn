import assert from 'node:assert/strict';
import test from 'node:test';

import { checksAgain, reasonsOf } from '../../ui/js/details/plan-report.js';

const texts = (blockers, more = {}) =>
  reasonsOf({ plan: { blockers }, ...more }).map(({ text }) => text);
const MISSING_MOD = { reference: 'main/game/redscript', state: 'missing', source: { kind: 'https' } };
const EXECUTABLE = { code: 'EXECUTABLE_PAYLOAD', executable: 'engine/tools/scc.exe' };

test('each reason of Modn has a text of its own', () => {
  const OCCUPIED = /already has files where this mod puts its own/;
  const known = {
    ALREADY_INSTALLED: /same archive is installed already/,
    NEEDED_MOD_CONFLICT: /does not fit with another mod of this change/,
    ALIASED_DESTINATION: /another name on this disk/,
    CASE_COLLISION: /other upper and lower case/,
    DESTINATION_UNREADABLE: /cannot read a folder/,
    DUPLICATE_DESTINATION: /Two files of this mod/,
    EXECUTABLE_PAYLOAD: /a program that Modn does not install/,
    EXISTING_FILE: OCCUPIED,
    FILE_DIRECTORY_COLLISION: /A file and a folder of this mod/,
    FILE_TOO_LARGE: /a file that is too large/,
    LINKED_DESTINATION: /is a link/,
    NON_DIRECTORY_ANCESTOR: /a file where this mod needs a folder/,
    NO_INSTALLABLE_FILES: /no files for this game/,
    REDMOD_DESTINATION_OCCUPIED: OCCUPIED,
    SOURCE_CHANGED: /changed while Modn read it/,
    TOO_MANY_FILES: /more files than Modn can install/,
    TOTAL_TOO_LARGE: /archive is too large/,
  };
  for (const [code, text] of Object.entries(known)) {
    const shown = texts([{ code, message: 'raw' }]);
    assert.equal(shown.length, 1, code);
    assert.match(shown[0], text, code);
  }
});

test('a reason without its own text makes no claim about the cause', () => {
  for (const code of ['NOT_INSTALLABLE', 'MIXED_FRAMEWORKS', 'INVALID_KIND', 'constructor', undefined]) {
    assert.deepEqual(texts([{ code, message: 'raw' }]), [
      'Modn does not accept the files of this archive for this game.',
    ]);
  }
});

test('a missing framework stops the install only when no required mod comes with it', () => {
  const blockers = [{ code: 'REDSCRIPT_NOT_INSTALLED', message: 'raw' }];
  assert.match(texts(blockers)[0], /needs a framework that the game does not have/);
  assert.equal(checksAgain({ plan: { blockers } }), false);

  const dependencies = [MISSING_MOD];
  assert.deepEqual(texts(blockers, { dependencies }), []);
  assert.equal(checksAgain({ plan: { blockers }, dependencies }), true);
  assert.equal(checksAgain({ plan: { blockers: [] }, dependencies }), false);
  assert.equal(texts([{ code: 'EXISTING_FILE' }], { dependencies }).length, 1);
});

test('a program is a question only when Modn asks about it', () => {
  const uncovered = { executables: [EXECUTABLE.executable] };
  assert.deepEqual(texts([EXECUTABLE], { approval: { uncovered } }), []);
  for (const approval of [null, {}, { uncovered: { executables: [] } }, { uncovered: { executables: ['other.exe'] } }]) {
    assert.match(texts([EXECUTABLE], { approval })[0], /a program that Modn does not install/);
  }
});

test('an empty plan is a reason only when nothing else explains it', () => {
  const empty = { code: 'NO_INSTALLABLE_FILES' };
  const approval = { uncovered: { executables: [EXECUTABLE.executable] } };
  assert.deepEqual(texts([EXECUTABLE, empty], { approval }), []);
  assert.deepEqual(texts([{ code: 'TOO_MANY_FILES' }, empty]), [
    'The archive has more files than Modn can install.',
  ]);
  assert.equal(texts([empty, empty]).length, 1, 'the rules of the game and Modn both report it');
});
