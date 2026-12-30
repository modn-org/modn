import { browse } from '../api.js';
import { pageOf } from './data.js';
import { noFilters } from './filters.js';

const PAGE_SIZE = 100;

/**
 * The display name of every managed package of an installation.
 * @param {{gameId: string, path: string}} ctx
 * @returns {Promise<Map<string, string>>} by package ID
 */
export async function packageNames(ctx) {
  const names = new Map();
  let page = 1;
  let pages = 1;
  while (page <= pages) {
    const answer = pageOf(
      await browse({ ...ctx, ...noFilters(), state: 'installed', page, pageSize: PAGE_SIZE }),
    );
    for (const { name, installedPackage } of answer.models) {
      names.set(installedPackage.id, name);
    }
    pages = answer.pages;
    page += 1;
  }
  return names;
}
