import { invoke } from '../api.js';

/**
 * Handles of clicked `nxm://` links that arrived since the last call.
 * @returns {Promise<string[]>}
 */
export async function takeNxmLinks() {
  return invoke('take_nxm_links', {});
}

/**
 * The catalog releases that one held link downloads, without its key.
 * @param {{handle: string}} args
 * @returns {Promise<{handle: string, game_domain: string, mod_id: number, file_id: number,
 *   matches: {selector: string, bucket: string, game: string, mod: string,
 *   version: string, current: boolean}[]}>}
 */
export async function resolveNxm({ handle }) {
  return invoke('resolve_nxm', { handle });
}

export async function dismissNxm({ handle }) {
  return invoke('dismiss_nxm', { handle });
}

/**
 * Who opens `nxm://` links now.
 * @returns {Promise<{handler: 'modn'|'other_program'|'unset'}>}
 */
export async function nxmHandlerStatus() {
  return invoke('nxm_handler_status', {});
}

/**
 * Makes Modn the `nxm://` handler, or gives the scheme back to the previous
 * handler.
 * @param {{register: boolean}} args
 * @returns {Promise<{message: string, handler: 'modn'|'other_program'|'unset'}>}
 */
export async function setNxmHandler({ register }) {
  return invoke('set_nxm_handler', { register });
}
