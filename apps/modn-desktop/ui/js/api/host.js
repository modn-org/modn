import { invoke } from './invoke.js';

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

export async function cancelRun({ runId }) {
  return invoke('host', { request: { op: 'cancel_run', runId } });
}
