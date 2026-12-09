/**
 * The only module that touches the Tauri global. Every wrapper routes through
 * one of the five typed domain commands (`cli_query`, `cli_write`, `theme`,
 * `nxm`, `host`) and returns the backend JSON unchanged; failures reject with
 * `{code, message, approval?}`.
 * The optional `approval` names the capabilities a refusal left uncovered, so
 * the ask flow can resend them as `allowNativeInjector` and `allowExecutables`.
 * @typedef {Object} Game
 * @property {string} game_id
 * @property {string} path
 * @property {string} [source]
 *
 * @typedef {Object} OwnedFile
 * @property {string} root
 * @property {string} destination
 * @property {string} blake3
 * @property {number} bytes
 *
 * @typedef {Object} ManagedPackage
 * @property {string} id
 * @property {boolean} pinned
 * @property {string} game_installation
 * @property {string} archive_blake3
 * @property {OwnedFile[]} files
 * @property {string[]} directories
 * @property {{bucket: string, game_id: string, mod_id: string}|null} catalog
 * @property {string} [mod_id]
 * @property {{kind: string, filename?: string}} source
 *
 * @typedef {Object} BucketPackage
 * @property {string} bucket
 * @property {number} schema_version
 * @property {string} id
 * @property {string} game
 * @property {string} name
 * @property {string} version
 * @property {string} [archive_format]
 * @property {string} [blake3]
 * @property {Object} source
 * @property {string[]} dependencies
 * @property {string} [homepage]
 * @property {boolean} native_injector
 * @property {string[]} [executables]
 *
 * @typedef {Object} PlanOperation
 * @property {string} source
 * @property {string} destination
 * @property {number} bytes
 * @property {string} [kind]
 * @property {string} [root]
 *
 * @typedef {Object} PlanBlocker
 * @property {string} code
 * @property {string} message
 *
 * @typedef {Object} Approval
 * @property {boolean} required
 * @property {{native_injector: boolean, executables: string[]}} uncovered
 *
 * @typedef {Object} ApprovalRequest
 * @property {boolean} nativeInjector
 * @property {string[]} executables
 *
 * @typedef {Object} CommandError
 * @property {string} code
 * @property {string} message
 * @property {ApprovalRequest} [approval]
 *
 * @typedef {Object} InstallPlan
 * @property {string} archive_blake3
 * @property {string} game_installation
 * @property {'reviewable'|'blocked'} status
 * @property {boolean} metadata_only
 * @property {PlanOperation[]} operations
 * @property {PlanBlocker[]} blockers
 * @property {string[]} skipped_generated_files
 * @property {string} review_identity
 * @property {Approval} [approval]
 *
 * @typedef {Object} ProgressEvent
 * @property {'resolve'|'download'|'extract'|'stage'|'commit'|'result'} phase
 * @property {string} [package]
 * @property {number} [bytes]
 * @property {number|null} [total]
 * @property {'succeeded'|'failed'|'cancelled'} [outcome]
 * @property {string} [error]
 */

/**
 * Calls one Rust domain command. The modules in `api/` call it too; nothing
 * else touches the Tauri global.
 */
export function invoke(command, args) {
  return window.__TAURI__.core.invoke(command, args);
}

export function newRunId() {
  if (window.crypto && typeof window.crypto.randomUUID === 'function') {
    return window.crypto.randomUUID();
  }
  return `run-${Date.now()}-${Math.random().toString(16).slice(2)}`;
}

function installation(gameId, path) {
  return { gameId, path };
}

function approvals(allowNativeInjector, allowExecutables) {
  return { allowNativeInjector, allowExecutables };
}

/** @returns {Promise<Game[]>} `modn game list` installations. */
export async function listGames() {
  return invoke('cli_query', { request: { op: 'list_games' } });
}

/** @param {{gameId: string}} args @returns {Promise<Game[]>} installations of one game. */
export async function listInstallations({ gameId }) {
  return invoke('cli_query', { request: { op: 'list_installations', gameId } });
}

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

/** @returns {Promise<string|null>} chosen `.zip` or `.7z` path; null on cancel. */
export async function pickArchive() {
  return invoke('host', { request: { op: 'pick_archive' } });
}

/** @returns {Promise<string|null>} chosen pack lockfile path; null on cancel. */
export async function pickPack() {
  return invoke('host', { request: { op: 'pick_pack' } });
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
export async function loadMedia({ gameId, modId }) {
  return invoke('cli_query', { request: { op: 'load_media', gameId, modId } });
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

export async function history({ gameId }) {
  return invoke('cli_query', { request: { op: 'history', gameId } });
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

export async function detectGames() {
  return invoke('cli_query', { request: { op: 'detect_games' } });
}

export async function activateGame({ gameId, path }) {
  return invoke('cli_query', {
    request: { op: 'activate_game', installation: installation(gameId, path) },
  });
}

export async function addGame({ gameId }) {
  return invoke('host', { request: { op: 'add_game', gameId } });
}

export async function removeGame({ gameId, path }) {
  return invoke('host', {
    request: { op: 'remove_game', installation: installation(gameId, path) },
  });
}

export async function play({ gameId, path }) {
  return invoke('cli_query', {
    request: { op: 'play', installation: installation(gameId, path) },
  });
}

/**
 * Returns the doctor report without copying it.
 * @returns {Promise<string>}
 */
export async function diagnostics() {
  return invoke('cli_query', { request: { op: 'diagnostics' } });
}

/**
 * Copies the doctor report to the system clipboard in the Tauri process.
 * @returns {Promise<void>}
 */
export async function copyDiagnostics() {
  return invoke('host', { request: { op: 'copy_diagnostics' } });
}

/**
 * Opens the folder that holds the diagnostics log, log.txt.
 * @returns {Promise<void>}
 */
export async function openLogFolder() {
  return invoke('host', { request: { op: 'open_log_folder' } });
}

/**
 * Stores the app appearance and updates the native window theme.
 * @param {'system'|'light'|'dark'} mode
 * @returns {Promise<{appearance: string}>}
 */
export async function setAppearance(mode) {
  return invoke('host', { request: { op: 'set_appearance', mode } });
}

/**
 * Themes registered or published for one game.
 * @param {string} [game] game id; omit to list every game.
 * @returns {Promise<{themes: Object[], diagnostics: Object[]}>}
 */
export async function listThemes(game) {
  return invoke('theme', { request: { op: 'list', game } });
}

/**
 * Resolves the theme to apply and stores the directory its assets come from.
 * @param {string} game
 * @returns {Promise<Object>} resolve answer with `asset_base`; `assets_dir`
 *   never reaches the webview.
 */
export async function resolveTheme(game) {
  return invoke('theme', { request: { op: 'resolve', game } });
}

/**
 * Stores one theme selection. `theme: null` stores the explicit no-theme
 * choice, so the game keeps the default look.
 * @param {string} game
 * @param {string|null} theme
 * @param {string} [variant]
 * @returns {Promise<{selected: {game: string, theme: string|null,
 *   variant: string|null}}>}
 */
export async function selectTheme(game, theme, variant) {
  return invoke('theme', {
    request: { op: 'select', game, theme: theme ?? null, variant },
  });
}

/**
 * Stores the explicit no-theme choice for one game.
 * @param {string} game
 * @returns {Promise<{selected: {game: string, theme: null}}>}
 */
export async function selectNoTheme(game) {
  return selectTheme(game, null);
}

/**
 * Clears one game's theme selection, or every selection.
 * @param {string} [game]
 * @returns {Promise<{reset: string[]}>}
 */
export async function resetTheme(game) {
  return invoke('theme', { request: { op: 'reset', game } });
}

/**
 * Opens a native folder picker, then registers the chosen theme folder.
 * @returns {Promise<Object|{cancelled: true}>} the register answer, or a
 *   cancel result when the picker closes.
 */
export async function importTheme() {
  return invoke('theme', { request: { op: 'import' } });
}

export async function cancelRun({ runId }) {
  return invoke('host', { request: { op: 'cancel_run', runId } });
}

export async function onProgress(runId, callback) {
  return window.__TAURI__.event.listen('modn://progress', (event) => {
    const payload = event.payload;
    if (payload && payload.runId === runId) {
      callback(payload.event);
    }
  });
}

export async function onNxmLink(callback) {
  return window.__TAURI__.event.listen('modn://nxm', () => callback());
}
