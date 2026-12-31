import assert from 'node:assert/strict';
import test from 'node:test';

import { findAllByClass, findByTestId } from './support/fake-dom.mjs';
import { ENTRY, PACKAGE, page } from './support/mod-page.mjs';

function user(number, bucket = 'main') {
  const id = `user-${String(number).padStart(2, '0')}`;
  return { ...ENTRY, bucket, id, name: `User ${number}`, dependencies: ['alpha'] };
}

function collection(id, mods = ['alpha'], bucket = 'main') {
  return { bucket, id, name: id.toUpperCase(), mods };
}

function rowsOf(section) {
  return findAllByClass(section, 'modn-details__related-item').map((row) =>
    row.children.map((child) => child.textContent),
  );
}

async function related({ users = [], packages = [], collections = [] }) {
  const { root } = await page({
    entries: [ENTRY, ...users],
    packages,
    answers: { list_collections: collections },
  });
  return {
    root,
    requiredBy: findByTestId(root, 'required-by'),
    inCollections: findByTestId(root, 'in-collections'),
  };
}

test('a mod that nothing needs and no collection contains shows neither section', async () => {
  const { requiredBy, inCollections } = await related({
    users: [{ ...user(1), dependencies: ['other'] }, user(2, 'friends')],
    collections: [collection('starter', ['other']), collection('extras', ['alpha'], 'friends')],
  });
  assert.equal(requiredBy.hidden, true);
  assert.equal(inCollections.hidden, true);
});

test('one of each links to its own page', async () => {
  const { requiredBy, inCollections } = await related({
    users: [user(1)],
    collections: [collection('starter')],
  });
  assert.equal(requiredBy.hidden, false);
  assert.equal(requiredBy.children[0].textContent, 'Required by (1)');
  assert.deepEqual(rowsOf(requiredBy), [['User 1']]);
  assert.equal(inCollections.children[0].textContent, 'In these collections (1)');
  const link = (section) => findAllByClass(section, 'modn-details__related-item')[0].children[0].href;
  assert.equal(link(requiredBy), '#/game/demo/mod/user-01?path=C%3A%2Fgame');
  assert.equal(link(inCollections), '#/game/demo/collections/main/starter?path=C%3A%2Fgame');
});

test('many start with the installed ones and open on request', async () => {
  const users = Array.from({ length: 10 }, (_, index) => user(index + 1));
  const installed = { ...PACKAGE, catalog: { bucket: 'main', mod_id: 'user-09' } };
  const elsewhere = { ...PACKAGE, catalog: { bucket: 'friends', mod_id: 'user-08' } };
  const { requiredBy, inCollections } = await related({
    users,
    packages: [installed, elsewhere],
    collections: Array.from({ length: 8 }, (_, index) => collection(`set-${index}`)),
  });
  assert.equal(rowsOf(requiredBy).length, 8);
  assert.deepEqual(rowsOf(requiredBy)[0], ['User 9', 'Installed']);
  assert.deepEqual(rowsOf(requiredBy)[1], ['User 1']);
  const all = requiredBy.children[2];
  assert.equal(all.textContent, 'Show all 10');
  all.onclick();
  assert.equal(rowsOf(requiredBy).length, 10);
  assert.equal(all.hidden, true);
  assert.equal(document.activeElement.textContent, 'User 8', 'the focus goes to the first new row');
  assert.equal(rowsOf(inCollections).length, 8);
  assert.equal(inCollections.children[2].hidden, true);
});
