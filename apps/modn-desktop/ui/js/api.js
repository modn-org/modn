/**
 * The webview API of Modn Desktop. Every wrapper routes through one of the five
 * typed domain commands (`cli_query`, `cli_write`, `theme`, `nxm`, `host`) and
 * returns the backend JSON unchanged; failures reject with `{code, message,
 * approval?}`. The wrappers live in the domain modules under `ui/js/api/`, and
 * `api/invoke.js` is the only module that touches the Tauri global.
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
 * @property {string[]} [kept_settings] settings files that stay as the player left them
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

export { invoke, newRunId } from './api/invoke.js';

export {
  activateGame,
  addGame,
  detectGames,
  listGames,
  listInstallations,
  play,
  removeGame,
} from './api/games.js';

export {
  adoptCatalog,
  browse,
  catalog,
  fomodInstaller,
  history,
  importPack,
  installArchive,
  installFomod,
  installMod,
  installNxmDirect,
  listPackages,
  loadMedia,
  loadThumbnails,
  planInstall,
  recover,
  setPin,
  undo,
  uninstall,
  update,
} from './api/library.js';

export {
  collectionSuggestion,
  declineCollection,
  featuredCollection,
  installCollection,
  listCollections,
  loadCollectionImage,
} from './api/collections.js';

export {
  autoImages,
  cancelRun,
  cancelThumbnails,
  copyDiagnostics,
  diagnostics,
  openLink,
  openLogFolder,
  pickArchive,
  pickPack,
  setAppearance,
  setAutoImages,
} from './api/host.js';

export { checkHealth } from './api/health.js';

export {
  loadOnlineImages,
  changeOnline,
  onlineCategories,
  onlineMod,
  onlineSource,
  reviewOnline,
  searchOnline,
} from './api/online.js';

export {
  importTheme,
  listThemes,
  resetTheme,
  resolveTheme,
  selectNoTheme,
  selectTheme,
} from './api/themes.js';

export { onNxmLink, onProgress } from './api/events.js';

export {
  dismissNxm,
  nxmHandlerStatus,
  planNxmDirect,
  resolveNxm,
  setNxmHandler,
  takeNxmLinks,
} from './api/nxm.js';

export {
  applyProfile,
  createProfile,
  deleteProfile,
  disableMod,
  enableMod,
  listConflicts,
  listProfiles,
  planProfileOrder,
  planProfileSwitch,
  repairMod,
  setProfileOrder,
  switchProfile,
} from './api/profiles.js';

export {
  bucketStatus,
  cacheStatus,
  checkForUpdate,
  installUpdate,
  nexusAuthClear,
  nexusAuthLogin,
  nexusAuthStatus,
  pruneCache,
  setUpdateSettings,
  updateMainBucket,
  updateSettings,
} from './api/settings.js';
