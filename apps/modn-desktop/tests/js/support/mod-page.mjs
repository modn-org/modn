import { render } from '../../../ui/js/details.js';
import { findByTestId, flush, installDom, installWindow } from './fake-dom.mjs';

export const CTX = { gameId: 'demo', modId: 'alpha', path: 'C:/game' };
export const ENTRY = {
  bucket: 'main',
  id: 'alpha',
  name: 'Alpha Kit',
  version: '2.0.0',
  blake3: 'new',
  sources: [{ kind: 'github-release', repository: 'ana/alpha', tag: 'v2', asset: 'a.zip' }],
};
export const PACKAGE = {
  id: 'pkg-1',
  version: '1.0.0',
  archive_blake3: 'old',
  pinned: false,
  catalog: { bucket: 'main', game_id: 'demo', mod_id: 'alpha' },
};

export async function page({ entries = [], packages = [], answers = {} } = {}) {
  const root = installDom().createElement('div');
  document.body.append(root);
  const calls = [];
  installWindow({
    invoke: async (command, args) => {
      calls.push({ command, args });
      const defaults = { catalog: entries, list_packages: packages, history: [], list_collections: [] };
      const answer = { ...defaults, ...answers }[command] ?? {};
      return typeof answer === 'function' ? answer(args) : answer;
    },
  });
  const controller = new AbortController();
  await render(root, CTX, controller.signal);
  await flush();
  return { root, calls, controller, text: (id) => findByTestId(root, id).textContent };
}

export async function openTab(id, options) {
  const view = await page(options);
  findByTestId(view.root, `tab-${id}`).click();
  await flush();
  return view;
}

export const countCalls = (calls, command) => calls.filter((call) => call.command === command).length;
export const texts = (node) => node.children.map((child) => child.textContent);
