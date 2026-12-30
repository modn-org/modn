import { approvals, installation, invoke } from './invoke.js';

/**
 * The collection that Modn suggests for a game's first install.
 * @param {{gameId: string, path: string}} args
 * @returns {Promise<{suggestion: Object|null}>}
 */
export async function collectionSuggestion({ gameId, path }) {
  return invoke('cli_query', {
    request: { op: 'collection_suggestion', installation: installation(gameId, path) },
  });
}

/**
 * The `featured` collection of `main` for a game; rejects with
 * COLLECTION_NOT_FOUND when the game has none.
 * @param {{gameId: string}} args
 * @returns {Promise<{mods: {id: string}[]}>}
 */
export async function featuredCollection({ gameId }) {
  return invoke('cli_query', { request: { op: 'featured_collection', gameId } });
}

/**
 * The collections of every bucket for a game, as `modn collection list`
 * reports them.
 * @param {{gameId: string}} args
 * @returns {Promise<{bucket: string, id: string, name: string,
 *   summary?: string, mods: string[], suggested: boolean}[]>}
 */
export async function listCollections({ gameId }) {
  return invoke('cli_query', { request: { op: 'list_collections', gameId } });
}

/**
 * Downloads the pinned image of a collection. `cancelThumbnails` stops it.
 * @param {{gameId: string, bucket: string, collection: string, batchId: string}} args
 * @returns {Promise<{index: number, src: string}[]>} empty without an image
 */
export async function loadCollectionImage({ gameId, bucket, collection, batchId }) {
  return invoke('cli_query', {
    request: { op: 'load_collection_image', gameId, bucket, collection, batchId },
  });
}

/**
 * Remember that the user declined a suggested collection.
 * @param {{gameId: string, bucket: string, collection: string}} args
 */
export async function declineCollection({ gameId, bucket, collection }) {
  return invoke('cli_query', {
    request: { op: 'decline_collection', gameId, bucket, collection },
  });
}

/**
 * Install the chosen mods of a collection as one stack.
 * @param {{gameId: string, path: string, bucket: string, collection: string,
 *   skip: string[], allowNativeInjector: boolean, allowExecutables: string[],
 *   runId: string}} args
 */
export async function installCollection({
  gameId,
  path,
  bucket,
  collection,
  skip = [],
  allowNativeInjector,
  allowExecutables = [],
  runId,
}) {
  return invoke('cli_write', {
    runId,
    request: {
      op: 'install_collection',
      installation: installation(gameId, path),
      bucket,
      collection,
      skip,
      approvals: approvals(allowNativeInjector, allowExecutables),
    },
  });
}
