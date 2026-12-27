/**
 * Calls back with each progress event of one run.
 * @param {string} runId
 * @param {(event: ProgressEvent) => void} callback
 * @returns {Promise<Function>} the unlisten handle
 */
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
