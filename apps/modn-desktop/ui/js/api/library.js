import { displayPath } from '../path.js';
import { approvals, installation, invoke } from './invoke.js';

/**
 * @param {{gameId: string, path: string}} args
 * @returns {Promise<ManagedPackage[]>} manager-owned packages for one installation.
 */
export async function listPackages({ gameId, path }) {
  return invoke('cli_query', {
    request: { op: 'list_packages', installation: installation(gameId, path) },
  });
}

/**
 * @param {{gameId: string, path: string, query?: string}} args
 * @returns {Promise<BucketPackage[]>} bucket catalog entries for the game.
 */
export async function catalog({ gameId, path, query }) {
  return invoke('cli_query', {
    request: { op: 'catalog', installation: installation(gameId, path), query },
  });
}

/**
 * One page of the mods of a game: the current catalog releases joined with
 * the installed packages.
 * @param {{gameId: string, path: string, text: string, tags: string[],
 *   state: string|null, sort: string, page: number, pageSize: number}} args
 * @returns {Promise<Object>} the JSON of `modn browse`
 */
export async function browse({ gameId, path, text, tags, state, sort, page, pageSize }) {
  return invoke('cli_query', {
    request: {
      op: 'browse',
      installation: installation(gameId, path),
      filters: { text, tags, state, sort, page, pageSize },
    },
  });
}

export async function planInstall({ gameId, path, modId }) {
  return invoke('cli_query', {
    request: { op: 'plan_install', installation: installation(gameId, path), modId },
  });
}

/**
 * Download the pinned images of a cataloged mod into the cache.
 * @param {{gameId: string, modId: string}} args
 * @returns {Promise<{index: number, src: string, type: string}[]>} verified
 *   files, each served from the `modn-media` protocol.
 */
export async function loadMedia({ gameId, bucket, modId }) {
  return invoke('cli_query', { request: { op: 'load_media', gameId, bucket, modId } });
}

/**
 * Download the first pinned image of several cataloged mods into the cache.
 * Modn answers with an empty list when automatic images are off.
 * @param {{gameId: string, mods: {bucket: string, modId: string}[], batchId: string}} args
 * @returns {Promise<{bucket: string, modId: string, src: string}[]>} the mods
 *   with a verified file; a failed mod is not in the list.
 */
export async function loadThumbnails({ gameId, mods, batchId }) {
  return invoke('cli_query', { request: { op: 'load_thumbnails', gameId, mods, batchId } });
}

/**
 * Installs the packages of a pack lockfile as one stack.
 * @param {{gameId: string, path: string, pack: string,
 *   allowNativeInjector: boolean, allowExecutables?: string[], runId: string}} args
 */
export async function importPack({
  gameId,
  path,
  pack,
  allowNativeInjector,
  allowExecutables = [],
  runId,
}) {
  return invoke('cli_write', {
    runId,
    request: {
      op: 'import_pack',
      installation: installation(gameId, path),
      pack,
      approvals: approvals(allowNativeInjector, allowExecutables),
    },
  });
}

/**
 * One-click install of a local archive. Runs the dry run and rechecks internally.
 * @param {{gameId: string, path: string, archive: string,
 *   allowNativeInjector: boolean, allowExecutables: string[], runId: string}} args
 * @returns {Promise<ManagedPackage>}
 */
export async function installArchive({
  gameId,
  path,
  archive,
  allowNativeInjector,
  allowExecutables = [],
  runId,
}) {
  return invoke('cli_write', {
    runId,
    request: {
      op: 'install_archive',
      installation: installation(gameId, path),
      archive,
      approvals: approvals(allowNativeInjector, allowExecutables),
    },
  });
}

/**
 * One-click uninstall of an owned package.
 * @param {{gameId: string, path: string, packageId: string, runId: string}} args
 * @returns {Promise<{uninstalled: string, packages: string[]}>}
 */
export async function uninstall({ gameId, path, packageId, runId }) {
  return invoke('cli_write', {
    runId,
    request: {
      op: 'uninstall',
      installation: installation(gameId, path),
      packageId,
    },
  });
}

/**
 * Catalog install by mod id. `nxm` is the handle of a clicked Nexus link;
 * the link itself stays in Rust.
 * @param {{gameId: string, path: string, modId: string,
 *   allowNativeInjector: boolean, allowExecutables: string[], nxm?: string|null,
 *   runId: string}} args
 * @returns {Promise<{package: string, installed: ManagedPackage}>}
 */
export async function installMod({
  gameId,
  path,
  modId,
  allowNativeInjector,
  allowExecutables = [],
  nxm = null,
  runId,
}) {
  return invoke('cli_write', {
    runId,
    request: {
      op: 'install_mod',
      installation: installation(gameId, path),
      modId,
      approvals: approvals(allowNativeInjector, allowExecutables),
      nxm,
    },
  });
}

/**
 * Installs one held Nexus link directly, without a catalog release. Rust
 * previews the download (`--dry-run --download`), commits only the reviewed
 * plan, and forgets the handle after the commit. With `selections` the
 * archive goes through its FOMOD installer instead.
 * @param {{gameId: string, path: string, nxm: string,
 *   allowNativeInjector?: boolean, allowExecutables?: string[],
 *   selections?: {steps: Object<string, Object<string, string[]>>}|null,
 *   runId: string}} args
 * @returns {Promise<Object>}
 */
export async function installNxmDirect({
  gameId,
  path,
  nxm,
  allowNativeInjector = false,
  allowExecutables = [],
  selections = null,
  runId,
}) {
  return invoke('cli_write', {
    runId,
    request: {
      op: 'install_nxm_direct',
      installation: installation(gameId, path),
      nxm,
      approvals: approvals(allowNativeInjector, allowExecutables),
      selections,
    },
  });
}

/**
 * Pin or unpin one managed package.
 * @param {{gameId: string, path: string, packageId: string, pinned: boolean}} args
 * @returns {Promise<{package: string, pinned: boolean, changed: boolean}>}
 */
export async function setPin({ gameId, path, packageId, pinned }) {
  return invoke('cli_query', {
    request: {
      op: 'set_pin',
      installation: installation(gameId, path),
      packageId,
      pinned,
    },
  });
}

/**
 * Recover the interrupted transactions of the manager state.
 * @param {{gameId: string}} args
 * @returns {Promise<{recovered: number}>}
 */
export async function recover({ gameId }) {
  return invoke('cli_query', { request: { op: 'recover', gameId } });
}

/**
 * Update one owned package.
 * @param {{gameId: string, path: string, packageId: string,
 *   allowNativeInjector: boolean, allowExecutables: string[], runId: string}} args
 * @returns {Promise<Object>} update report with `plan`, `files` and `blockers`.
 */
export async function update({
  gameId,
  path,
  packageId,
  allowNativeInjector,
  allowExecutables = [],
  runId,
}) {
  return invoke('cli_write', {
    runId,
    request: {
      op: 'update',
      installation: installation(gameId, path),
      packageId,
      approvals: approvals(allowNativeInjector, allowExecutables),
    },
  });
}

/**
 * The operations of one installation, newest first.
 * @param {{gameId: string, path: string}} args
 * @returns {Promise<Object[]>}
 */
export async function history({ gameId, path }) {
  const entries = await invoke('cli_query', { request: { op: 'history', gameId } });
  return Array.isArray(entries)
    ? entries.filter((entry) => displayPath(entry?.installation) === displayPath(path))
    : [];
}

/**
 * Undo one operation.
 * @param {{operationId: string, allowNativeInjector?: boolean,
 *   allowExecutables?: string[], runId: string}} args
 * @returns {Promise<{kind: string, installed: Object[], removed: string[], undo: string}>}
 *   Rejects with `CommandError`; an approval refusal fills `approval` with the
 *   native injector and executable paths the ask must send back.
 */
export async function undo({
  operationId,
  allowNativeInjector = false,
  allowExecutables = [],
  runId,
}) {
  return invoke('cli_write', {
    runId,
    request: {
      op: 'undo',
      operationId,
      approvals: approvals(allowNativeInjector, allowExecutables),
    },
  });
}

/**
 * The FOMOD installer schema of a local archive, as `modn fomod show`
 * reports it, or null when the archive has no installer.
 * @param {{archive: string}} args
 * @returns {Promise<Object|null>}
 */
export async function fomodInstaller({ archive }) {
  return invoke('cli_query', { request: { op: 'fomod_installer', archive } });
}

/**
 * Installs a local archive through its FOMOD installer with the chosen
 * options, after a dry run of the same choices.
 * @param {{gameId: string, path: string, archive: string,
 *   selections: {steps: Object<string, Object<string, string[]>>},
 *   runId: string}} args
 * @returns {Promise<Object>}
 */
export async function installFomod({ gameId, path, archive, selections, runId }) {
  return invoke('cli_write', {
    runId,
    request: {
      op: 'install_fomod',
      installation: installation(gameId, path),
      archive,
      selections,
    },
  });
}

/**
 * Records ownership of a manual install from the verified catalog release
 * of one mod. Game files never change.
 * @param {{gameId: string, path: string, modId: string, runId: string}} args
 * @returns {Promise<Object>}
 */
export async function adoptCatalog({ gameId, path, modId, runId }) {
  return invoke('cli_write', {
    runId,
    request: {
      op: 'adopt_catalog',
      installation: installation(gameId, path),
      modId,
    },
  });
}
