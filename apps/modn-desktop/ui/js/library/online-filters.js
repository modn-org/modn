const SORTS = new Set(['updated', 'newest', 'downloads', 'rating']);
const TEXT_LIMIT = 200;
const LAST_PAGE = 10_000;
export const CATEGORY_LIMIT = 16;

/**
 * What the page of the online mod site shows. The route holds it.
 * @typedef {Object} OnlineFilters
 * @property {string} text
 * @property {string[]} categories at most 16 IDs; a mod has at least one of them
 * @property {'updated'|'newest'|'downloads'|'rating'} sort
 * @property {number} page from 1
 * @property {boolean} deprecated also show mods that their author gave up
 * @property {boolean} adult also show adult content
 */

/**
 * @param {URLSearchParams} params
 * @returns {OnlineFilters} an unknown value counts as no filter
 */
export function readOnlineFilters(params) {
  const sort = params.get('sort') || '';
  const page = Number(params.get('page'));
  return {
    text: (params.get('q') || '').trim().slice(0, TEXT_LIMIT),
    categories: [...new Set(params.getAll('category').filter(Boolean))].slice(0, CATEGORY_LIMIT),
    sort: SORTS.has(sort) ? sort : 'updated',
    page: Number.isSafeInteger(page) && page > 0 && page <= LAST_PAGE ? page : 1,
    deprecated: params.get('deprecated') === '1',
    adult: params.get('adult') === '1',
  };
}

/**
 * @param {OnlineFilters} filters
 * @param {URLSearchParams} params receives every filter that is set
 */
export function writeOnlineFilters(filters, params) {
  if (filters.text) {
    params.set('q', filters.text);
  }
  for (const id of filters.categories) {
    params.append('category', id);
  }
  if (filters.sort !== 'updated') {
    params.set('sort', filters.sort);
  }
  if (filters.page > 1) {
    params.set('page', String(filters.page));
  }
  for (const name of ['deprecated', 'adult']) {
    if (filters[name]) {
      params.set(name, '1');
    }
  }
}
