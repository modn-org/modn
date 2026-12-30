import { installation, invoke } from './invoke.js';

/** @returns {Promise<string|null>} chosen `.zip` or `.7z` path; null on cancel. */
export async function pickArchive() {
  return invoke('host', { request: { op: 'pick_archive' } });
}

/** @returns {Promise<string|null>} chosen pack lockfile path; null on cancel. */
export async function pickPack() {
  return invoke('host', { request: { op: 'pick_pack' } });
}

/**
 * Returns the doctor report without copying it.
 * @returns {Promise<string>}
 */
export async function diagnostics() {
  return invoke('cli_query', { request: { op: 'diagnostics' } });
}

/**
 * Copies the doctor report of one installation to the system clipboard in the
 * Tauri process. Without a path the report is about the default installation.
 * @param {{gameId: string, path: string}} args
 * @returns {Promise<void>}
 */
export async function copyDiagnostics({ gameId, path }) {
  const game = path ? installation(gameId, path) : null;
  return invoke('host', { request: { op: 'copy_diagnostics', installation: game } });
}

/**
 * Opens the folder that holds the diagnostics log, log.txt.
 * @returns {Promise<void>}
 */
export async function openLogFolder() {
  return invoke('host', { request: { op: 'open_log_folder' } });
}

/**
 * Opens an HTTPS address in the default browser.
 * @param {{url: string}} args
 * @returns {Promise<void>}
 */
export async function openLink({ url }) {
  return invoke('host', { request: { op: 'open_link', url } });
}

/**
 * Stores the app appearance and updates the native window theme.
 * @param {'system'|'light'|'dark'} mode
 * @returns {Promise<{appearance: string}>}
 */
export async function setAppearance(mode) {
  return invoke('host', { request: { op: 'set_appearance', mode } });
}

/** @returns {Promise<{enabled: boolean}>} whether the Library loads images without a click. */
export async function autoImages() {
  return invoke('host', { request: { op: 'auto_images' } });
}

/**
 * @param {{enabled: boolean}} args
 * @returns {Promise<{enabled: boolean}>}
 */
export async function setAutoImages({ enabled }) {
  return invoke('host', { request: { op: 'set_auto_images', enabled } });
}

/** Stops the downloads of one `loadThumbnails` call. */
export async function cancelThumbnails({ batchId }) {
  return invoke('host', { request: { op: 'cancel_thumbnails', batchId } });
}

export async function cancelRun({ runId }) {
  return invoke('host', { request: { op: 'cancel_run', runId } });
}
