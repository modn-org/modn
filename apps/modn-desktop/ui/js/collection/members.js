import { modelOf } from '../details/model.js';
import { libraryModel } from '../library/data.js';

/**
 * The mods of a collection in its own order. Only the releases of the bucket
 * that publishes the collection count, because an install uses those.
 * @param {{bucket: string, mods: string[]}} collection
 * @param {Object[]} entries
 * @param {Object[]} packages
 * @returns {{id: string, model: import('../library/data.js').LibraryModel|null}[]}
 *   a mod that the bucket does not publish, and that is not installed, has no model
 */
export function membersOf({ bucket, mods }, entries, packages) {
  const releases = entries.filter((entry) => entry.bucket === bucket);
  const owned = packages.filter(({ catalog }) => catalog?.bucket === bucket);
  return mods.map((id) => {
    const { name, entry, installed, hasUpdate } = modelOf(id, releases, owned);
    const known = entry || installed;
    const item = { name, release: entry, package: installed, update_available: hasUpdate };
    return { id, model: known ? libraryModel(item) : null };
  });
}

/**
 * The mods that Install all leaves out: the ones that are installed, in any
 * version, and the ones that the bucket does not publish.
 * @param {ReturnType<typeof membersOf>} members
 * @returns {string[]}
 */
export function skippedBy(members) {
  return members.filter(({ model }) => !model || model.installedPackage).map(({ id }) => id);
}

/**
 * @param {ReturnType<typeof membersOf>} members
 * @returns {string}
 */
export function stateText(members) {
  const installed = members.filter(({ model }) => model?.installedPackage).length;
  const missing = members.filter(({ model }) => !model).length;
  const parts = [`${installed} of ${members.length} installed`];
  if (missing > 0) {
    parts.push(`${missing} unavailable`);
  }
  return parts.join(' · ');
}
