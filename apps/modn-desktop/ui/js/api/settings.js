import { invoke, newRunId } from './invoke.js';

/** @returns {Promise<{present: boolean, name: string, title?: string|null, release?: string|null, digest?: string|null, sequence?: number|null, updated_at?: string|null, buckets?: Array<Object>}>} */
export async function bucketStatus() {
  return invoke('cli_query', { request: { op: 'bucket_status' } });
}

/** @param {{runId?: string}} [args] */
export async function updateMainBucket({ runId = newRunId() } = {}) {
  return invoke('cli_write', {
    runId,
    request: { op: 'update_main_bucket' },
  });
}

/** @returns {Promise<{bytes: number, count: number, unusedBytes: number, unusedCount: number, localBytes: number, localCount: number}>} */
export async function cacheStatus() {
  return invoke('cli_query', { request: { op: 'cache_status' } });
}

/** @returns {Promise<{confirmed: boolean, removedCount?: number, removedBytes?: number}>} */
export async function pruneCache() {
  return invoke('host', { request: { op: 'prune_cache' } });
}

/** @returns {Promise<{signedIn: boolean, source: 'credential_store'|'environment'|null}>} */
export async function nexusAuthStatus() {
  return invoke('cli_query', { request: { op: 'nexus_auth_status' } });
}

/** @param {{runId?: string}} [args] */
export async function nexusAuthLogin({ runId = newRunId() } = {}) {
  return invoke('cli_write', {
    runId,
    request: { op: 'nexus_auth_login' },
  });
}

/** @returns {Promise<{signedIn: boolean, source: null}>} */
export async function nexusAuthClear() {
  return invoke('cli_query', { request: { op: 'nexus_auth_clear' } });
}

/** @returns {Promise<{version: string, channel: 'stable'|'nightly', checkOnStartup: boolean}>} */
export async function updateSettings() {
  return invoke('host', { request: { op: 'update_settings' } });
}

/**
 * @param {{channel: 'stable'|'nightly', checkOnStartup: boolean}} args
 * @returns {Promise<{version: string, channel: 'stable'|'nightly', checkOnStartup: boolean}>}
 */
export async function setUpdateSettings({ channel, checkOnStartup }) {
  return invoke('host', {
    request: { op: 'set_update_settings', channel, checkOnStartup },
  });
}

/**
 * @returns {Promise<{status: 'available'|'up_to_date'|'unavailable', version?: string, notes?: string, reason?: string, channel: 'stable'|'nightly'}>}
 */
export async function checkForUpdate() {
  return invoke('host', { request: { op: 'check_for_update' } });
}

/**
 * Installs `version` and restarts Modn. It answers without an install when the
 * newest version is another one.
 * @param {{version: string, runId?: string}} args
 * @returns {Promise<{status?: 'available'|'up_to_date'|'unavailable', version?: string, notes?: string, reason?: string, channel?: 'stable'|'nightly'}>}
 */
export async function installUpdate({ version, runId = newRunId() }) {
  return invoke('cli_write', { runId, request: { op: 'install_update', version } });
}
