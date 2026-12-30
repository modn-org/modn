/**
 * Reads the history operation ID a write result carries. Only the top-level
 * `operationId` counts: a result without one gets a plain toast, because
 * guessing from package IDs can bind the toast to a later operation.
 * @param {unknown} result
 * @returns {string}
 */
export function operationIdOf(result) {
  if (!result || typeof result !== 'object') {
    return '';
  }
  return typeof result.operationId === 'string' ? result.operationId : '';
}

/**
 * Whether Modn can undo a history entry. The way back from a profile switch
 * is another switch.
 * @param {{kind?: string}} entry
 * @returns {boolean}
 */
export function hasUndo(entry) {
  return entry.kind !== 'profile_switch';
}
