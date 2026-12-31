import { browse } from '../api.js';
import { pageOf } from './data.js';
import { noFilters } from './filters.js';

const PAGE_SIZE = 100;

/**
 * Every mod of an installation that Modn manages.
 * @param {{gameId: string, path: string}} ctx
 * @returns {Promise<import('./data.js').LibraryModel[]>}
 */
export async function installedMods(ctx) {
  const mods = [];
  let page = 1;
  let pages = 1;
  while (page <= pages) {
    const answer = pageOf(
      await browse({ ...ctx, ...noFilters(), state: 'installed', page, pageSize: PAGE_SIZE }),
    );
    mods.push(...answer.models);
    pages = answer.pages;
    page += 1;
  }
  return mods;
}

/**
 * The display name of every managed package of an installation.
 * @param {{gameId: string, path: string}} ctx
 * @returns {Promise<Map<string, string>>} by package ID
 */
export async function packageNames(ctx) {
  const mods = await installedMods(ctx);
  return new Map(mods.map(({ name, installedPackage }) => [installedPackage.id, name]));
}
