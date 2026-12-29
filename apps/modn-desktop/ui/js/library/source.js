import { browse } from '../api.js';
import { pageOf } from './data.js';
import { noFilters } from './filters.js';

const PAGE_SIZE = 30;
const ROW_SIZE = 12;

/**
 * The mods that a game page shows, from `modn browse`. Answers stay in memory
 * until `clear`, so Back shows an earlier page at once.
 * @param {{gameId: string, path: string}} ctx
 */
export function createModSource(ctx) {
  const answers = new Map();

  function requestFor(page, filters) {
    const listed = page === 'browse' || page === 'installed';
    const wanted = listed ? filters : noFilters();
    return {
      gameId: ctx.gameId,
      path: ctx.path,
      ...wanted,
      state: page === 'installed' ? 'installed' : wanted.state || null,
      pageSize: listed ? PAGE_SIZE : 1,
    };
  }

  /**
   * @param {import('./pages.js').PageId} page
   * @param {import('./filters.js').Filters} filters
   * @returns {import('./data.js').LibraryPage|undefined} an answer in memory
   */
  function kept(page, filters) {
    return answers.get(JSON.stringify(requestFor(page, filters)));
  }

  /**
   * @param {import('./pages.js').PageId} page
   * @param {import('./filters.js').Filters} filters
   * @returns {Promise<import('./data.js').LibraryPage>}
   */
  async function load(page, filters) {
    const request = requestFor(page, filters);
    const result = pageOf(await browse(request));
    answers.set(JSON.stringify(request), result);
    return result;
  }

  /**
   * @param {string} sort
   * @returns {Promise<import('./data.js').LibraryModel[]>} the first mods in this order
   */
  async function first(sort) {
    const request = { ...requestFor('home', noFilters()), sort, pageSize: ROW_SIZE };
    const key = JSON.stringify(request);
    const known = answers.get(key);
    if (known) {
      return known.models;
    }
    const result = pageOf(await browse(request));
    answers.set(key, result);
    return result.models;
  }

  return { kept, load, first, clear: () => answers.clear() };
}

/**
 * @param {import('./data.js').LibraryPage} result
 * @returns {string}
 */
export function countText({ total, page, models }) {
  if (total === 0) {
    return 'No mods';
  }
  const first = (page - 1) * PAGE_SIZE + 1;
  const last = first + models.length - 1;
  return `Showing ${first}–${last} of ${total} ${total === 1 ? 'mod' : 'mods'}`;
}
