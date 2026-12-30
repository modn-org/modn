import { installation, invoke } from './invoke.js';

/**
 * @typedef {Object} Profile
 * @property {string} name
 * @property {boolean} active
 * @property {{package: string, rank: number, enabled: boolean}[]} packages
 *   in priority order, winner first
 *
 * @typedef {Object} SwitchPlan
 * @property {string} from
 * @property {string} to
 * @property {string[]} entering package IDs
 * @property {string[]} leaving package IDs
 * @property {{path: string}[]} write
 * @property {{path: string}[]} remove
 * @property {number} bytes_to_write
 *
 * @typedef {Object} OrderReport
 * @property {string} profile
 * @property {{path: string, action: string, from: string|null, to: string|null}[]} changes
 *   the files that get another winner, with package IDs
 */

/**
 * @param {{gameId: string, path: string}} args
 * @returns {Promise<{profiles: Profile[]}>}
 */
export async function listProfiles({ gameId, path }) {
  return invoke('cli_query', {
    request: { op: 'list_profiles', installation: installation(gameId, path) },
  });
}

/**
 * Creates an inactive profile, empty or with the mods of another profile.
 * @param {{gameId: string, path: string, name: string, copyOf?: string|null}} args
 */
export async function createProfile({ gameId, path, name, copyOf = null }) {
  return invoke('cli_query', {
    request: { op: 'create_profile', installation: installation(gameId, path), name, copyOf },
  });
}

/**
 * @param {{gameId: string, path: string, name: string}} args
 * @returns {Promise<SwitchPlan>}
 */
export async function planProfileSwitch({ gameId, path, name }) {
  return invoke('cli_query', {
    request: { op: 'plan_profile_switch', installation: installation(gameId, path), name },
  });
}

/** @param {{gameId: string, path: string, name: string, runId: string}} args */
export async function switchProfile({ gameId, path, name, runId }) {
  return invoke('cli_write', {
    runId,
    request: { op: 'switch_profile', installation: installation(gameId, path), name },
  });
}

/**
 * The files that a complete priority order would change, without a write.
 * @param {{gameId: string, path: string, name: string, packages: string[]}} args
 *   `packages` has every mod of the profile, winner first
 * @returns {Promise<OrderReport>}
 */
export async function planProfileOrder({ gameId, path, name, packages }) {
  return invoke('cli_query', {
    request: {
      op: 'plan_profile_order',
      installation: installation(gameId, path),
      name,
      packages,
    },
  });
}

/**
 * Stores a complete priority order and its files in one transaction.
 * @param {{gameId: string, path: string, name: string, packages: string[]}} args
 * @returns {Promise<OrderReport>}
 */
export async function setProfileOrder({ gameId, path, name, packages }) {
  return invoke('cli_query', {
    request: {
      op: 'set_profile_order',
      installation: installation(gameId, path),
      name,
      packages,
    },
  });
}

/**
 * Deletes an inactive profile after a native confirmation.
 * @param {{gameId: string, path: string, name: string}} args
 * @returns {Promise<Object|null>} null when the user keeps the profile
 */
export async function deleteProfile({ gameId, path, name }) {
  return invoke('host', {
    request: { op: 'delete_profile', installation: installation(gameId, path), name },
  });
}

/**
 * Turns one mod on or off in the active profile.
 * @param {{gameId: string, path: string, packageId: string, enabled: boolean}} args
 */
export async function setEnabled({ gameId, path, packageId, enabled }) {
  return invoke('cli_query', {
    request: {
      op: 'set_enabled',
      installation: installation(gameId, path),
      packageId,
      enabled,
    },
  });
}
