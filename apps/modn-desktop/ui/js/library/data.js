/**
 * @typedef {Object} LibraryModel
 * @property {string} modId
 * @property {string} name
 * @property {string} version
 * @property {string} bucket
 * @property {boolean} nativeInjector
 * @property {boolean} hasUpdate
 * @property {string[]} authors
 * @property {string[]} tags
 * @property {boolean} hasImage
 * @property {boolean} featured
 * @property {string} releasedOn
 * @property {number} requiredBy other mods in the bucket that need this mod
 * @property {{id: string, pinned: boolean, enabled?: boolean,
 *   provider?: {provider: string, package: string, version: string}|null}|null} installedPackage
 */

/**
 * One page of mods, with the counts around it.
 * @typedef {Object} LibraryPage
 * @property {LibraryModel[]} models
 * @property {number} total
 * @property {number} page
 * @property {number} pages
 * @property {{name: string, count: number}[]} tags
 * @property {string[]} sorts
 * @property {{all: number, installed: number, available: number}} game
 *   counts for the game without any filter
 * @property {{packageId: string, name: string}[]} updates
 */

function list(value) {
  return Array.isArray(value) ? value : [];
}

/**
 * @param {Object} item one item of `modn browse`
 * @returns {LibraryModel}
 */
export function libraryModel(item) {
  const release = item.release || null;
  const installed = item.package || null;
  const catalog = installed?.catalog || null;
  return {
    modId: release?.id || catalog?.mod_id || installed?.mod_id || installed?.id || item.name,
    name: item.name,
    version: (release || installed)?.version || installed?.provider?.version || '',
    bucket: release?.bucket || catalog?.bucket || '',
    nativeInjector: Boolean(release?.native_injector),
    hasUpdate: Boolean(item.update_available),
    authors: list(release?.authors),
    tags: list(release?.tags),
    hasImage: list(release?.media).length > 0,
    featured: Boolean(item.featured),
    releasedOn: release?.released_on || '',
    requiredBy: item.required_by || 0,
    installedPackage: installed,
  };
}

/**
 * @param {Object} answer the JSON of `modn browse`
 * @returns {LibraryPage}
 */
export function pageOf(answer) {
  const game = answer?.game || {};
  return {
    models: list(answer?.items).map(libraryModel),
    total: answer?.total || 0,
    page: answer?.page || 1,
    pages: answer?.pages || 1,
    tags: list(answer?.tags),
    sorts: list(answer?.sorts),
    game: {
      all: game.all || 0,
      installed: game.installed || 0,
      available: game.not_installed || 0,
    },
    updates: list(answer?.updates).map((update) => ({
      packageId: update.package_id,
      name: update.name,
    })),
  };
}
