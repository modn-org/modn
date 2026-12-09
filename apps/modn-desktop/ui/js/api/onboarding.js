import { invoke } from '../api.js';

/**
 * The FOMOD installer schema of a local archive, as `modn fomod show`
 * reports it, or null when the archive has no installer.
 * @param {{archive: string}} args
 * @returns {Promise<Object|null>}
 */
export async function fomodInstaller({ archive }) {
  return invoke('cli_query', { request: { op: 'fomod_installer', archive } });
}

/**
 * Installs a local archive through its FOMOD installer with the chosen
 * options, after a dry run of the same choices.
 * @param {{gameId: string, path: string, archive: string,
 *   selections: {steps: Object<string, Object<string, string[]>>},
 *   runId: string}} args
 * @returns {Promise<Object>}
 */
export async function installFomod({ gameId, path, archive, selections, runId }) {
  return invoke('cli_write', {
    runId,
    request: {
      op: 'install_fomod',
      installation: { gameId, path },
      archive,
      selections,
    },
  });
}

/**
 * Records ownership of a manual install from the verified catalog release
 * of one mod. Game files never change.
 * @param {{gameId: string, path: string, modId: string, runId: string}} args
 * @returns {Promise<Object>}
 */
export async function adoptCatalog({ gameId, path, modId, runId }) {
  return invoke('cli_write', {
    runId,
    request: {
      op: 'adopt_catalog',
      installation: { gameId, path },
      modId,
    },
  });
}

/**
 * The collections of every bucket for a game, as `modn collection list`
 * reports them.
 * @param {{gameId: string}} args
 * @returns {Promise<{bucket: string, id: string, name: string,
 *   summary?: string, mods: string[], suggested: boolean}[]>}
 */
export async function listCollections({ gameId }) {
  return invoke('cli_query', { request: { op: 'list_collections', gameId } });
}
