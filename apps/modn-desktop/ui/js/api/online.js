import { invoke } from './invoke.js';

/**
 * @typedef {{package: string, name: string, author: string, summary: string,
 *   version: string|null, page_url: string, image_url: string|null,
 *   categories: string[], downloads: number|null, rating: number|null,
 *   updated_on: string|null, deprecated: boolean, adult: boolean,
 *   catalog: {bucket: string, mod: string, name: string}|null}} OnlineEntry
 *   `catalog` names the bucket mod that has the same package
 */

/**
 * The online mod site that the module of a game names. This makes no request
 * to the site.
 * @param {{gameId: string}} args
 * @returns {Promise<{provider: {id: string, name: string}|null}>}
 */
export async function onlineSource({ gameId }) {
  return invoke('cli_query', { request: { op: 'online_source', gameId } });
}

/**
 * One page of a search on the online mod site.
 * @param {{gameId: string, text: string, categories: string[], sort: string,
 *   page: number, deprecated: boolean, adult: boolean}} args
 * @returns {Promise<{entries: OnlineEntry[], has_more: boolean, total: number|null,
 *   stale_seconds: number|null}>} `stale_seconds` is the age of a stored
 *   answer that stands in for a site that failed
 */
export async function searchOnline({
  gameId,
  text,
  categories,
  sort,
  page,
  deprecated,
  adult,
}) {
  return invoke('cli_query', {
    request: {
      op: 'search_online',
      gameId,
      search: { text, categories, sort, page, deprecated, adult },
    },
  });
}

/** @returns {Promise<{categories: {id: string, name: string}[]}>} */
export async function onlineCategories({ gameId }) {
  return invoke('cli_query', { request: { op: 'online_categories', gameId } });
}

/**
 * @param {{gameId: string, package: string}} args
 * @returns {Promise<{entry: OnlineEntry, description: string|null,
 *   versions: {version: string, released_on: string|null, size: number|null}[],
 *   provider: {id: string, name: string}, stale_seconds: number|null}>}
 */
export async function onlineMod({ gameId, package: name }) {
  return invoke('cli_query', { request: { op: 'online_mod', gameId, package: name } });
}

/**
 * Downloads images of online mods. It returns nothing while automatic images
 * are off, and leaves out an image that failed. `cancelThumbnails` stops it.
 * @param {{gameId: string, urls: string[], batchId: string}} args
 * @returns {Promise<{url: string, src: string}[]>}
 */
export async function loadOnlineImages({ gameId, urls, batchId }) {
  return invoke('cli_query', { request: { op: 'load_online_images', gameId, urls, batchId } });
}
