/**
 * @typedef {Object} LibraryModel
 * @property {string} key
 * @property {string} modId
 * @property {string} name
 * @property {string} version
 * @property {string} bucket
 * @property {boolean} nativeInjector
 * @property {boolean} hasUpdate
 * @property {string[]} authors
 * @property {string[]} tags
 * @property {boolean} hasImage
 * @property {Object|null} installedPackage
 */

function strings(value) {
  return Array.isArray(value) ? value.filter((item) => typeof item === 'string') : [];
}

function pickPackage(candidates, bucket) {
  return (
    candidates.find(
      (pkg) => pkg.catalog && typeof pkg.catalog === 'object' && pkg.catalog.bucket === bucket,
    ) || null
  );
}

function packageModel(pkg, modId) {
  const catalog = pkg.catalog && typeof pkg.catalog === 'object' ? pkg.catalog : null;
  return {
    key: `package-${pkg.id}`,
    modId,
    name: modId,
    version: pkg.version || '',
    bucket: catalog ? catalog.bucket : '',
    nativeInjector: false,
    hasUpdate: false,
    authors: [],
    tags: [],
    hasImage: false,
    installedPackage: pkg,
  };
}

/**
 * @param {Object[]} entries catalog entries
 * @param {Object[]} packages owned packages
 * @returns {LibraryModel[]}
 */
export function mergeLibrary(entries, packages) {
  const installed = new Map();
  const manual = [];
  for (const pkg of packages) {
    const catalogMod = pkg.catalog && typeof pkg.catalog === 'object' ? pkg.catalog.mod_id : null;
    const modId = catalogMod || pkg.mod_id;
    if (!modId) {
      manual.push(pkg);
      continue;
    }
    const list = installed.get(modId);
    if (list) {
      list.push(pkg);
    } else {
      installed.set(modId, [pkg]);
    }
  }
  const matched = new Set();
  const models = entries.map((entry) => {
    const bucket = entry.bucket || 'main';
    const candidates = (installed.get(entry.id) || []).filter((pkg) => !matched.has(pkg));
    const pkg = pickPackage(candidates, bucket);
    if (pkg) {
      matched.add(pkg);
    }
    return {
      key: pkg
        ? `catalog-${bucket}-${entry.id}-${pkg.id}`
        : `catalog-${bucket}-${entry.id}`,
      modId: entry.id,
      name: entry.name || entry.id,
      version: entry.version || '',
      bucket: entry.bucket || '',
      nativeInjector: Boolean(entry.native_injector),
      hasUpdate: Boolean(pkg && pkg.version && entry.version && pkg.version !== entry.version),
      authors: strings(entry.authors),
      tags: strings(entry.tags),
      hasImage: Array.isArray(entry.media) && entry.media.length > 0,
      installedPackage: pkg,
    };
  });
  for (const [modId, list] of installed) {
    for (const pkg of list) {
      if (!matched.has(pkg)) {
        models.push(packageModel(pkg, modId));
      }
    }
  }
  for (const pkg of manual) {
    models.push({
      key: `manual-${pkg.id}`,
      modId: pkg.mod_id || pkg.id,
      name: pkg.mod_id || pkg.id,
      version: pkg.version || '',
      bucket: '',
      nativeInjector: false,
      hasUpdate: false,
      authors: [],
      tags: [],
      hasImage: false,
      installedPackage: pkg,
    });
  }
  models.sort((left, right) => left.name.localeCompare(right.name));
  return models;
}

/**
 * @param {LibraryModel[]} models
 * @param {'all'|'installed'|'available'} filter
 * @param {string} query matches the mod ID or the name
 * @param {string} [tag] keeps only the models with this tag
 * @returns {LibraryModel[]}
 */
export function visibleModels(models, filter, query, tag = '') {
  const needle = query.trim().toLowerCase();
  return models.filter((model) => {
    if (filter === 'installed' && !model.installedPackage) {
      return false;
    }
    if (filter === 'available' && model.installedPackage) {
      return false;
    }
    if (tag && !model.tags.includes(tag)) {
      return false;
    }
    return (
      !needle ||
      model.name.toLowerCase().includes(needle) ||
      model.modId.toLowerCase().includes(needle)
    );
  });
}

/**
 * The tags of the catalog models, sorted and without repeats.
 * @param {LibraryModel[]} models
 * @returns {string[]}
 */
export function tagsOf(models) {
  return [...new Set(models.flatMap((model) => model.tags))].sort((left, right) =>
    left.localeCompare(right),
  );
}

/**
 * The models of one view. `featured` keeps the mods of the featured
 * collection in its order; `name` keeps every model sorted by name.
 * @param {LibraryModel[]} models sorted by name
 * @param {'featured'|'name'} view
 * @param {string[]} featured mod IDs of the featured collection
 * @returns {LibraryModel[]}
 */
export function viewModels(models, view, featured) {
  if (view !== 'featured') {
    return models;
  }
  const rank = new Map(featured.map((id, index) => [id, index]));
  return models
    .filter((model) => rank.has(model.modId) && model.bucket === 'main')
    .sort((left, right) => rank.get(left.modId) - rank.get(right.modId));
}

/**
 * The installed packages that Update all updates: unpinned, with a newer
 * catalog release.
 * @param {LibraryModel[]} models
 * @returns {LibraryModel[]}
 */
export function updatable(models) {
  return models.filter(
    (model) => model.hasUpdate && model.installedPackage && model.installedPackage.pinned !== true,
  );
}
