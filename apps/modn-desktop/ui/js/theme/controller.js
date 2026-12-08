import * as api from '../api.js';
import { messageFor } from '../messages.js';
import { showToast } from '../toast.js';
import { applyTheme, browserEnvironment } from './loader.js';
let generation = 0;
let ticket = 0;
let activeGame = null;
const MAX_NOTICES = 50;
const shownNotices = new Set();
function applyResolved(resolved) {
  return applyTheme(resolved, browserEnvironment());
}
/**
 * One toast line for one diagnostic. The rule id and the file come first so a
 * person can find the rule in the theme authoring checklist.
 * @param {{rule?: string, path?: string|null, message?: string}} diagnostic
 * @returns {string}
 */
export function diagnosticLine(diagnostic) {
  const rule = diagnostic.rule || 'theme-error';
  const path = diagnostic.path || 'the theme';
  return `Theme not applied: ${rule} in ${path}: ${diagnostic.message || ''}`.trim();
}
function fallbackLine(fallback) {
  return `Theme not applied: ${fallback.reason}: ${fallback.message}`;
}
function concernsActiveTheme(diagnostic, game, resolved) {
  if (!resolved.theme || resolved.fallback) {
    return true;
  }
  return diagnostic.theme === `${game}/${resolved.theme.id}`;
}
function rememberNotice(key) {
  if (shownNotices.has(key)) {
    return false;
  }
  if (shownNotices.size >= MAX_NOTICES) {
    const oldest = shownNotices.values().next().value;
    shownNotices.delete(oldest);
  }
  shownNotices.add(key);
  return true;
}
function noticeKey(game, resolved, text) {
  const theme = resolved.theme || {};
  return `${game}|${theme.id || ''}|${theme.variant || ''}|${text}`;
}
export function resetNoticeMemory() {
  shownNotices.clear();
}
function stale() {
  return { applied: false, stale: true };
}
/**
 * Opens a game visit. The visit generation invalidates every selection that
 * was queued for an earlier visit, even when the user returns to the same game
 * before that selection starts.
 * @param {string} game
 */
function enterGame(game) {
  if (game === activeGame) {
    return;
  }
  activeGame = game;
  generation += 1;
}
/**
 * Resolves and applies the theme of one game.
 *
 * Each call takes a resolve ticket. An answer with an older ticket is dropped
 * after the promise settles, so navigating to another game cannot repaint the
 * newer screen. A failed current request removes the previous game's sheets
 * before it reports `unavailable`.
 * @param {string} game
 * @param {{api?: Object, applyTheme?: Function, toast?: Function}} [deps]
 * @returns {Promise<Object>}
 */
export async function loadThemeForGame(game, deps = {}) {
  const client = deps.api || api;
  const apply = deps.applyTheme || applyResolved;
  const toast = deps.toast || showToast;
  enterGame(game);
  const expected = ++ticket;
  let resolved;
  try {
    resolved = await client.resolveTheme(game);
  } catch (error) {
    if (expected !== ticket) {
      return stale();
    }
    apply({ theme: null });
    return { applied: false, unavailable: true, message: messageFor(error) };
  }
  if (expected !== ticket || (resolved && resolved.stale === true)) {
    return stale();
  }
  const result = apply(resolved);
  const diagnostics = Array.isArray(resolved.diagnostics) ? resolved.diagnostics : [];
  const active = diagnostics.find((diagnostic) => concernsActiveTheme(diagnostic, game, resolved));
  let notice = null;
  if (active) {
    notice = diagnosticLine(active);
  } else if (resolved.fallback) {
    notice = fallbackLine(resolved.fallback);
  } else if (!result.applied && result.error) {
    notice = `Theme not applied: ${result.error.message || 'the stylesheet is invalid'}`;
  }
  if (notice && rememberNotice(noticeKey(game, resolved, notice))) {
    toast(notice);
  }
  return {
    ...result,
    unavailable: false,
    disabled: resolved.disabled || null,
    diagnostics,
  };
}
let selectionDepth = 0;
let selectionTail = Promise.resolve();
/**
 * Runs a selection in click order. `enqueueGen` is the game visit at the click,
 * so a selection that waits behind another one is dropped when the user leaves
 * that visit before it starts. Two selections queued in one visit keep the same
 * generation and both run.
 * @param {Function} run
 * @returns {Promise<Object>}
 */
function queueSelection(run) {
  const enqueueGen = generation;
  const guarded = () =>
    generation === enqueueGen ? run() : Promise.resolve(stale());
  const next = selectionDepth === 0 ? guarded() : selectionTail.then(guarded, guarded);
  selectionDepth += 1;
  selectionTail = next.then(
    () => {
      selectionDepth -= 1;
    },
    () => {
      selectionDepth -= 1;
    },
  );
  return next;
}
async function storeAndApply(game, store, deps) {
  if (activeGame !== game) {
    return stale();
  }
  const start = generation;
  await store();
  if (generation !== start || activeGame !== game) {
    return stale();
  }
  return loadThemeForGame(game, deps);
}
/**
 * Selects a theme and its variant, then resolves and applies the selection.
 *
 * The visit generation and game are checked after the selection settles, so a
 * selection that finishes after the user navigated away applies nothing.
 * @param {string} game
 * @param {string} theme
 * @param {string|null} variant
 * @param {{api?: Object, applyTheme?: Function, toast?: Function}} [deps]
 * @returns {Promise<Object>}
 */
export function selectAndApply(game, theme, variant, deps = {}) {
  const client = deps.api || api;
  return queueSelection(() =>
    storeAndApply(
      game,
      () => client.selectTheme(game, theme, variant === '' ? undefined : variant),
      deps,
    ),
  );
}
/**
 * Stores the explicit no-theme choice, then resolves and applies the default.
 *
 * The visit generation and game are checked after the selection settles, so a
 * selection that finishes after the user navigated away applies nothing.
 * @param {string} game
 * @param {{api?: Object, applyTheme?: Function, toast?: Function}} [deps]
 * @returns {Promise<Object>}
 */
export function selectNoneAndApply(game, deps = {}) {
  const client = deps.api || api;
  return queueSelection(() => storeAndApply(game, () => client.selectTheme(game, null), deps));
}
/**
 * Clears the selection of one game, then resolves and applies the default.
 * @param {string} game
 * @param {{api?: Object, applyTheme?: Function, toast?: Function}} [deps]
 * @returns {Promise<Object>}
 */
export function resetAndApply(game, deps = {}) {
  const client = deps.api || api;
  return queueSelection(() => storeAndApply(game, () => client.resetTheme(game), deps));
}
/**
 * Registers an imported theme and returns the answer unchanged.
 *
 * A refusal that carries diagnostics is returned rather than thrown, so the
 * panel can list each rule. Other failures still reject.
 * @param {string} game
 * @param {{api?: Object}} [deps]
 * @returns {Promise<Object>}
 */
export async function importAndRefresh(game, deps = {}) {
  const client = deps.api || api;
  try {
    return await client.importTheme();
  } catch (error) {
    if (error && Array.isArray(error.diagnostics)) {
      return error;
    }
    throw error;
  }
}
/**
 * Removes the theme sheets and drops any pending answer, so the shell returns
 * to the default theme when no game is active.
 *
 * The resolve ticket moves past every request that is still in flight. That
 * request keeps its own ticket-scoped base, so it cannot become the root the
 * current screen reads and no stylesheet of the default theme points at it.
 * @param {{applyTheme?: Function}} [deps]
 * @returns {Object}
 */
export function clearTheme(deps = {}) {
  const apply = deps.applyTheme || applyResolved;
  ticket += 1;
  generation += 1;
  activeGame = null;
  return apply({ theme: null });
}
