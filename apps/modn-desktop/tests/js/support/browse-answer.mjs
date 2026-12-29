function stateOf(item) {
  if (!item.package) {
    return 'not-installed';
  }
  return item.update_available ? 'update-available' : 'installed';
}

function hasState(item, state) {
  return !state || stateOf(item) === state || (state === 'installed' && item.package !== null);
}

const SORT_KEYS = {
  featured: (item) => (item.featured ? '1' : ''),
  updated: (item) => item.release.released_on || '',
  required: (item) => (item.required_by > 0 ? String(item.required_by).padStart(4, '0') : ''),
};

/**
 * Answers a `browse` request as `modn browse` does, for a small catalog.
 * @param {Object[]} releases sorted by name; `featured` marks a featured mod
 * @param {Object[]} packages installed packages with a `catalog.mod_id`
 * @param {Object} filters the filters of the request
 */
export function browseAnswer(releases, packages, filters) {
  const items = releases.map((release) => {
    const installed = packages.find((pkg) => pkg.catalog.mod_id === release.id) || null;
    return {
      name: release.name,
      release,
      package: installed,
      update_available: installed !== null && installed.version !== release.version,
      required_by: releases.filter((other) => (other.dependencies || []).includes(release.id)).length,
      featured: release.featured === true,
    };
  });
  const sorts = Object.keys(SORT_KEYS).filter((sort) => items.some(SORT_KEYS[sort]));
  const found = items.filter(
    (item) =>
      hasState(item, filters.state) &&
      item.name.toLowerCase().includes(filters.text.toLowerCase()) &&
      filters.tags.every((tag) => (item.release.tags || []).includes(tag)),
  );
  const key = SORT_KEYS[filters.sort] || (() => '');
  found.sort((left, right) => (key(left) < key(right)) - (key(left) > key(right)));
  const counts = new Map();
  for (const tag of found.flatMap((item) => item.release.tags || [])) {
    counts.set(tag, (counts.get(tag) || 0) + 1);
  }
  const pages = Math.max(1, Math.ceil(found.length / filters.pageSize));
  const page = Math.min(filters.page, pages);
  return {
    items: found.slice((page - 1) * filters.pageSize, page * filters.pageSize),
    total: found.length,
    page,
    pages,
    tags: [...counts].map(([name, count]) => ({ name, count })),
    sorts: ['name', ...sorts],
    game: {
      all: items.length,
      installed: packages.length,
      not_installed: items.length - packages.length,
      update_available: items.filter((item) => item.update_available).length,
    },
    updates: items
      .filter((item) => item.update_available && !item.package.pinned)
      .map((item) => ({ package_id: item.package.id, name: item.name })),
  };
}
