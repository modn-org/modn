const STATES = new Set(['installed', 'not-installed', 'update-available']);
const SORTS = new Set(['name', 'featured', 'updated', 'new', 'required']);
const TEXT_LIMIT = 200;

/**
 * What the list of mods shows. The route holds it, so Back restores it.
 * @typedef {Object} Filters
 * @property {string} text part of the mod ID or name
 * @property {string[]} tags tags that a mod must all have
 * @property {''|'installed'|'not-installed'|'update-available'} state
 * @property {'name'|'featured'|'updated'|'new'|'required'} sort
 * @property {number} page from 1
 */

/** @returns {Filters} */
export function noFilters() {
  return { text: '', tags: [], state: '', sort: 'name', page: 1 };
}

/**
 * @param {URLSearchParams} params
 * @returns {Filters} an unknown value counts as no filter
 */
export function readFilters(params) {
  const state = params.get('state') || '';
  const sort = params.get('sort') || '';
  const page = Number(params.get('page'));
  return {
    text: (params.get('q') || '').trim().slice(0, TEXT_LIMIT),
    tags: [...new Set(params.getAll('tag').filter(Boolean))],
    state: STATES.has(state) ? state : '',
    sort: SORTS.has(sort) ? sort : 'name',
    page: Number.isSafeInteger(page) && page > 0 ? page : 1,
  };
}

/**
 * @param {Filters} filters
 * @param {URLSearchParams} params receives every filter that is set
 */
export function writeFilters(filters, params) {
  if (filters.text) {
    params.set('q', filters.text);
  }
  for (const tag of filters.tags) {
    params.append('tag', tag);
  }
  if (filters.state) {
    params.set('state', filters.state);
  }
  if (filters.sort !== 'name') {
    params.set('sort', filters.sort);
  }
  if (filters.page > 1) {
    params.set('page', String(filters.page));
  }
}
