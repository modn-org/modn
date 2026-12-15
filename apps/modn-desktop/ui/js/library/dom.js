import { displayPath } from '../path.js';

/**
 * @param {string} tag
 * @param {string} [className]
 * @param {string} [text]
 * @returns {HTMLElement}
 */
export function element(tag, className, text) {
  const node = document.createElement(tag);
  if (className) {
    node.className = className;
  }
  if (text !== undefined) {
    node.textContent = text;
  }
  return node;
}

/**
 * Builds a mod details route for one installation.
 * @param {{gameId: string, path: string}} ctx
 * @param {string} modId
 * @returns {string}
 */
export function detailsHref(ctx, modId) {
  const path = ctx.path ? `?path=${encodeURIComponent(ctx.path)}` : '';
  return `#/game/${encodeURIComponent(ctx.gameId)}/mod/${encodeURIComponent(modId)}${path}`;
}

/**
 * @param {AbortSignal|null|undefined} signal
 * @param {() => void} cleanup
 */
export function onViewAbort(signal, cleanup) {
  if (!signal) {
    return;
  }
  if (signal.aborted) {
    cleanup();
    return;
  }
  signal.addEventListener('abort', cleanup, { once: true });
}

/**
 * @param {{path: string}[]} installations
 * @param {{gameId: string}} ctx
 * @returns {HTMLElement}
 */
export function installationList(installations, ctx) {
  const list = element('ul', 'modn-list');
  list.dataset.testid = 'installation-list';
  if (installations.length === 0) {
    list.append(element('li', 'modn-muted', 'This game is not registered.'));
    return list;
  }
  for (const game of installations) {
    const item = element('li', 'modn-row');
    const link = element('a', 'modn-link', displayPath(game.path));
    link.href =
      `#/game/${encodeURIComponent(ctx.gameId)}?path=${encodeURIComponent(game.path)}`;
    link.dataset.testid = 'open-installation';
    item.append(link);
    list.append(item);
  }
  return list;
}

/**
 * Two-letter placeholder for a tile without cover art.
 * @param {string} name
 * @returns {string}
 */
export function initials(name) {
  const words = name.trim().split(/\s+/).filter(Boolean);
  const letters = words.slice(0, 2).map((word) => word[0].toUpperCase());
  return letters.join('') || '?';
}
