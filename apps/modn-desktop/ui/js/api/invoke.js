/**
 * The Tauri boundary. This is the only module that touches the Tauri global;
 * every wrapper under `ui/js/api/` calls it, so the webview reaches exactly the
 * five typed domain commands.
 */

/**
 * Calls one Rust domain command.
 * @param {string} command `cli_query`, `cli_write`, `theme`, `nxm` or `host`
 * @param {Object} args the `request` payload, plus `runId` for a write
 * @returns {Promise<*>} the backend JSON unchanged
 */
export function invoke(command, args) {
  return window.__TAURI__.core.invoke(command, args);
}

/** A run id that is unique within the window. */
export function newRunId() {
  if (window.crypto && typeof window.crypto.randomUUID === 'function') {
    return window.crypto.randomUUID();
  }
  return `run-${Date.now()}-${Math.random().toString(16).slice(2)}`;
}

/** The `installation` object that the installation operations take. */
export function installation(gameId, path) {
  return { gameId, path };
}

/** The explicit approvals of one write. */
export function approvals(allowNativeInjector, allowExecutables) {
  return { allowNativeInjector, allowExecutables };
}
