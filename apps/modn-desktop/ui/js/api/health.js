import { installation, invoke } from './invoke.js';

/**
 * @typedef {{severity: 'problem'|'warning'|'info', code: string, package: string|null,
 *   files: number}} Finding
 *   `package` is null when the finding is about the game
 */

/**
 * Checks the files and the mods of one installation. The check writes nothing.
 * @param {{gameId: string, path: string}} args
 * @returns {Promise<{findings: Finding[], profile: string|null}>} worst first,
 *   with the name of the active profile
 */
export async function checkHealth({ gameId, path }) {
  return invoke('cli_query', {
    request: { op: 'check_health', installation: installation(gameId, path) },
  });
}
