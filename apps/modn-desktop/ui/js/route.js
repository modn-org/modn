import { readFilters } from './library/filters.js';
import { pageFor } from './library/pages.js';

/**
 * Reads a location hash such as `#/game/balatro/browse?path=C%3A%2FGames`.
 * @param {string} hash
 * @returns {{view: 'home'|'library'|'details'|'collection'|'settings'|null, [key: string]: unknown}}
 *   `view` is null when no screen has this route
 */
export function parseRoute(hash) {
  const [pathPart, queryPart = ''] = (hash.replace(/^#/, '') || '/').split('?');
  const segments = pathPart.split('/').filter(Boolean).map(decodeURIComponent);
  const params = new URLSearchParams(queryPart);
  const path = params.get('path') || '';
  if (segments.length === 0) {
    return { view: 'home', path: '' };
  }
  if (segments.length === 1 && segments[0] === 'settings') {
    return { view: 'settings', path: '' };
  }
  const [root, gameId, section, modId] = segments;
  const nxm = params.get('nxm');
  const page = pageFor(section);
  if (root === 'game' && (segments.length === 2 || segments.length === 3) && page) {
    return { view: 'library', gameId, page, path, nxm, filters: readFilters(params) };
  }
  if (root === 'game' && section === 'mod' && segments.length === 4) {
    return { view: 'details', gameId, modId, path, nxm };
  }
  if (root === 'game' && section === 'collections' && segments.length === 5) {
    const [, , , bucket, collectionId] = segments;
    return { view: 'collection', gameId, bucket, collectionId, path };
  }
  return { view: null };
}
