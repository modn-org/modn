const SOURCES = {
  'github-release': { label: 'GitHub release', detail: (source) => source.repository },
  git: { label: 'Git repository', detail: (source) => source.repository },
  https: { label: 'direct download', detail: (source) => hostOf(source.url) },
  nexus: { label: 'Nexus Mods', detail: () => '' },
  manual: { label: 'local archive', detail: () => '' },
};

const KIND_LABELS = {
  install: 'Installed',
  update: 'Updated',
  uninstall: 'Uninstalled',
  undo: 'Undid',
  profile_switch: 'Switched the profile',
};

function text(value) {
  return typeof value === 'string' ? value : '';
}

function list(value) {
  return Array.isArray(value) ? value.filter((item) => item && typeof item === 'object') : [];
}

function hostOf(url) {
  return URL.canParse(url) ? new URL(url).host : '';
}

/**
 * Finds the owned package whose catalog or stored id is the requested mod.
 * A package from a bucket comes before an own archive with the same id.
 * @param {Object[]} packages
 * @param {string} modId
 * @returns {Object|null}
 */
export function installedOf(packages, modId) {
  const owned = list(packages);
  return (
    owned.find((pkg) => pkg.catalog?.mod_id === modId) ||
    owned.find((pkg) => !pkg.catalog && (pkg.mod_id || pkg.id) === modId) ||
    null
  );
}

function commitOf(entry, repository) {
  const sources = list(entry.sources).filter(({ kind }) => kind === 'git');
  const listed = sources.find((source) => source.repository === repository);
  return (listed || (entry.sources?.[0]?.kind === 'git' ? sources[0] : undefined))?.commit;
}

/**
 * Whether the installed package is the catalog release. As in `modn update`,
 * the archive hash or the commit decides, not the version label.
 * @param {Object} installed
 * @param {Object} entry
 * @returns {boolean}
 */
export function isRelease(installed, entry) {
  const { source } = installed;
  return source?.kind === 'git'
    ? source.commit === commitOf(entry, source.repository)
    : installed.archive_blake3 === entry.blake3;
}

/**
 * Joins the catalog release and the installed package of one mod. Two buckets
 * can have a mod with this id, so an installed mod uses the release of its own
 * bucket, and only that release can update it.
 * @param {string} modId
 * @param {Object[]} entries
 * @param {Object[]} packages
 * @returns {{name: string, entry: Object|null, installed: Object|null, hasUpdate: boolean}}
 */
export function modelOf(modId, entries, packages) {
  const installed = installedOf(packages, modId);
  const origin = installed?.catalog;
  const entry =
    list(entries).find((item) => item.id === modId && (!origin || item.bucket === origin.bucket)) ||
    null;
  return {
    name: text(entry?.name) || modId,
    entry,
    installed,
    hasUpdate: Boolean(origin && entry) && !isRelease(installed, entry),
  };
}

/**
 * @param {{entry: Object|null, installed: Object|null}} model
 * @returns {string}
 */
export function versionOf(model) {
  if (model.entry && text(model.entry.version)) {
    return text(model.entry.version);
  }
  return model.installed ? text(model.installed.version) : '';
}

/**
 * @param {{entry: Object|null}} model
 * @returns {string}
 */
export function bucketOf(model) {
  return text(model.entry?.bucket) || text(model.installed?.catalog?.bucket);
}

/**
 * Where the archive of the mod comes from.
 * @param {{entry: Object|null, installed: Object|null}} model
 * @returns {string}
 */
export function sourceOf({ entry, installed }) {
  const source = entry ? list(entry.sources)[0] : installed?.source;
  const kind = SOURCES[source?.kind];
  if (!kind) {
    return '';
  }
  const label = kind.label[0].toUpperCase() + kind.label.slice(1);
  return [label, text(kind.detail(source))].filter(Boolean).join(' · ');
}

/**
 * Short description built from catalog facts. A bucket may set its own
 * description; otherwise the bucket and source kind describe the mod.
 * @param {Object|null} entry
 * @returns {string}
 */
export function describeMod(entry) {
  if (!entry || typeof entry !== 'object') {
    return 'This mod is not in the bucket catalog.';
  }
  if (text(entry.description).trim()) {
    return text(entry.description).trim();
  }
  const bucket = text(entry.bucket);
  const placement = bucket ? `from the ${bucket} bucket` : 'from the bucket catalog';
  const source = SOURCES[list(entry.sources)[0]?.kind]?.label;
  return source
    ? `Available ${placement} via ${source}.`
    : `Available ${placement}.`;
}

/**
 * @param {{entry: Object|null, installed: Object|null, hasUpdate: boolean}} model
 * @returns {string}
 */
export function stateLabel(model) {
  if (!model.installed) {
    return 'Not installed';
  }
  const version = text(model.installed.version);
  return [
    version ? `Installed ${version}` : 'Installed',
    model.installed.enabled === false ? 'Disabled' : '',
    model.installed.pinned === true ? 'Pinned' : '',
    model.hasUpdate ? `Update to ${text(model.entry.version)} available` : '',
  ]
    .filter(Boolean)
    .join(' · ');
}

/**
 * Keeps the history entries that touch this mod, newest first.
 * @param {Object[]} entries
 * @param {string} modId
 * @param {string} [packageId]
 * @returns {Object[]}
 */
export function historyForMod(entries, modId, packageId) {
  if (!Array.isArray(entries)) {
    return [];
  }
  const concerning = entries.filter((entry) => {
    if (!entry || typeof entry !== 'object' || !Array.isArray(entry.packages)) {
      return false;
    }
    return entry.packages.some((pkg) => {
      if (!pkg || typeof pkg !== 'object') {
        return false;
      }
      if (text(pkg.mod_id) === modId) {
        return true;
      }
      return Boolean(
        packageId &&
          (text(pkg.package_id_before) === packageId ||
            text(pkg.package_id_after) === packageId),
      );
    });
  });
  return concerning.sort((left, right) =>
    text(right.recorded_at).localeCompare(text(left.recorded_at)),
  );
}

/**
 * @param {Object} entry
 * @returns {string}
 */
export function undoLabel(entry) {
  const kind = text(entry && entry.kind);
  const label = KIND_LABELS[kind] || 'Changed';
  const pkg = entry && Array.isArray(entry.packages) ? entry.packages[0] : null;
  const release = pkg && pkg.release_after && typeof pkg.release_after === 'object'
    ? pkg.release_after
    : null;
  const version = release ? text(release.version) : '';
  return version ? `${label} ${version}` : label;
}

/**
 * @param {string} value recorded timestamp
 * @returns {string}
 */
export function formatWhen(value) {
  const time = Date.parse(text(value));
  if (!Number.isFinite(time)) {
    return '';
  }
  return new Date(time).toLocaleString();
}
