import assert from 'node:assert/strict';
import test from 'node:test';

import { pageOf } from '../../ui/js/library/data.js';

test('a listed mod joins its release with its installed package', () => {
  const pkg = { id: 'pkg-a', version: '1.0', pinned: false, catalog: { bucket: 'main', mod_id: 'alpha' } };
  const [model] = pageOf({
    items: [
      {
        name: 'Alpha',
        release: {
          id: 'alpha',
          bucket: 'main',
          version: '2.0',
          authors: ['Ann'],
          tags: ['ui'],
          released_on: '2026-05-01',
          native_injector: true,
          media: [{ url: 'https://example.invalid/a.png' }],
        },
        package: pkg,
        update_available: true,
        featured: true,
        required_by: 3,
      },
    ],
  }).models;
  assert.deepEqual(model, {
    modId: 'alpha',
    name: 'Alpha',
    version: '2.0',
    bucket: 'main',
    nativeInjector: true,
    hasUpdate: true,
    authors: ['Ann'],
    tags: ['ui'],
    hasImage: true,
    featured: true,
    releasedOn: '2026-05-01',
    requiredBy: 3,
    installedPackage: pkg,
  });
});

test('a package without a release keeps its own names and offers no update', () => {
  const { models } = pageOf({
    items: [
      { name: 'Removed', package: { id: 'p-1', version: '1.0', catalog: { bucket: 'old', mod_id: 'removed' } } },
      { name: 'Archive', package: { id: 'p-2', version: '4.2', mod_id: 'archive' } },
      { name: 'Manual', package: { id: 'p-3', version: '9.0', catalog: null } },
    ],
  });
  assert.deepEqual(
    models.map(({ modId, bucket, version, hasUpdate }) => [modId, bucket, version, hasUpdate]),
    [
      ['removed', 'old', '1.0', false],
      ['archive', '', '4.2', false],
      ['p-3', '', '9.0', false],
    ],
  );
});

test('an answer without fields is an empty page', () => {
  assert.deepEqual(pageOf(null), {
    models: [],
    total: 0,
    page: 1,
    pages: 1,
    tags: [],
    sorts: [],
    game: { all: 0, installed: 0, available: 0 },
    updates: [],
  });
});
