import { installation, invoke } from './invoke.js';

/** @returns {Promise<Game[]>} `modn game list` installations. */
export async function listGames() {
  return invoke('cli_query', { request: { op: 'list_games' } });
}

/** @param {{gameId: string}} args @returns {Promise<Game[]>} installations of one game. */
export async function listInstallations({ gameId }) {
  return invoke('cli_query', { request: { op: 'list_installations', gameId } });
}

export async function detectGames() {
  return invoke('cli_query', { request: { op: 'detect_games' } });
}

export async function activateGame({ gameId, path }) {
  return invoke('cli_query', {
    request: { op: 'activate_game', installation: installation(gameId, path) },
  });
}

export async function addGame({ gameId }) {
  return invoke('host', { request: { op: 'add_game', gameId } });
}

export async function removeGame({ gameId, path }) {
  return invoke('host', {
    request: { op: 'remove_game', installation: installation(gameId, path) },
  });
}

export async function play({ gameId, path }) {
  return invoke('cli_query', {
    request: { op: 'play', installation: installation(gameId, path) },
  });
}
