/**
 * Calls one Rust domain command.
 * @param {string} command `cli_query`, `cli_write`, `theme`, `nxm` or `host`
 * @param {Object} args the `request` payload, plus `runId` for a write
 * @returns {Promise<*>} the backend JSON unchanged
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

export function installation(gameId, path) {
  return { gameId, path };
}

export function approvals(allowNativeInjector, allowExecutables) {
  return { allowNativeInjector, allowExecutables };
}
