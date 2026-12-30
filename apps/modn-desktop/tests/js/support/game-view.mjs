import { render, showPage } from '../../../ui/js/library.js';
import { parseRoute } from '../../../ui/js/route.js';
import { browseAnswer } from './browse-answer.mjs';
import { installDom, installWindow } from './fake-dom.mjs';

export const GAME = { gameId: 'demo', path: 'C:/game' };

/**
 * Mounts a game view with a small catalog. A write to `location.hash` moves
 * the view, as the router of the app does.
 */
export async function mountGame({
  page = 'home',
  nxm = null,
  mods = [],
  packages = [],
  answers = {},
} = {}) {
  installDom();
  const calls = [];
  const replies = {
    list_installations: [{ game_id: 'demo', path: 'C:/game' }],
    browse: ({ filters }) => browseAnswer(mods, packages, filters),
    check_health: { findings: [] },
    list_collections: [{ bucket: 'main', id: 'extras', name: 'Extras', mods: ['beta'] }],
    ...answers,
  };
  const { window, timers } = installWindow({
    invoke: async (command, args) => {
      calls.push({ command, args });
      const reply = replies[command] ?? {};
      return typeof reply === 'function' ? reply(args) : reply;
    },
  });
  const visited = [];
  window.location = {
    get hash() {
      return visited.at(-1) || '';
    },
    set hash(hash) {
      visited.push(hash);
      showPage(parseRoute(hash));
    },
  };
  window.history.replaceState = (_state, _title, hash) => {
    visited.splice(-1, 1, hash);
  };
  const root = document.createElement('div');
  document.body.append(root);
  const controller = new AbortController();
  await render(root, { ...GAME, page, nxm }, controller.signal);
  const asked = () =>
    calls.filter((call) => call.command === 'browse').map((call) => call.args.filters);
  return { root, calls, replies, controller, timers, visited, asked };
}
