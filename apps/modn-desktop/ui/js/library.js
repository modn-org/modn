import { listInstallations, onlineSource } from './api.js';
import { messageFor } from './messages.js';
import { createCollectionsCard } from './library/collections.js';
import { pageOf } from './library/data.js';
import { element, installationList, onViewAbort } from './library/dom.js';
import { noFilters } from './library/filters.js';
import { createFomodSheet } from './library/fomod.js';
import { createModGrid } from './library/grid.js';
import { createHeader } from './library/header.js';
import { createHealth } from './library/health.js';
import { createInstallArchive } from './library/install-archive.js';
import { openNxmDirect } from './library/nxm-direct.js';
import { createOnline } from './library/online.js';
import { createPackImport } from './library/pack-import.js';
import { createPager } from './library/pager.js';
import { createPageNavigation, pageHref } from './library/pages.js';
import { createProfiles } from './library/profiles.js';
import { createRecentMenu } from './library/recent.js';
import { createRecovery } from './library/recovery.js';
import { createHomeRows } from './library/rows.js';
import { createSidebar } from './library/sidebar.js';
import { countText, createModSource } from './library/source.js';
import { createSuggestionHost } from './library/suggestion-host.js';
import { createSummary } from './library/summary.js';
import { createThumbnails } from './library/thumbnails.js';
import { createUndoLauncher, undoHooks } from './library/tile.js';
import { gameLabel } from './home/data.js';
import { createUpdateAll } from './library/update-all.js';

const LOADING = 'Loading mods…';

let mounted = null;

/**
 * Shows another page, or other filters, of the mounted game. The view, its
 * running operations and an open wizard or review stay.
 * @param {{gameId: string, path: string, page: import('./library/pages.js').PageId,
 *   filters?: import('./library/filters.js').Filters, nxm?: string|null}} ctx
 * @returns {boolean} false when the route needs a new view
 */
export function showPage(ctx) {
  return mounted !== null && mounted(ctx);
}

/**
 * Library view: one game installation with its Home, Browse, online mod site,
 * Installed, Collections and Profiles pages and one-click operations.
 * @param {HTMLElement} root
 * @param {{gameId: string, path: string, page: import('./library/pages.js').PageId,
 *   filters?: import('./library/filters.js').Filters, nxm?: string|null}} ctx
 * @param {AbortSignal} [signal]
 */
export async function render(root, ctx, signal) {
  if (signal?.aborted) {
    return;
  }
  const state = {
    result: pageOf(null),
    page: ctx.page,
    filters: ctx.filters || noFilters(),
    loadToken: 0,
    shown: null,
  };
  let installations = [];
  try {
    installations = await listInstallations({ gameId: ctx.gameId });
  } catch {
    installations = [];
  }

  const view = element('div', 'modn-view modn-library');
  const status = element('p', 'modn-status');
  status.setAttribute('role', 'status');
  status.dataset.testid = 'library-status';
  const undoHost = element('div', 'modn-actions');
  const fomodHost = element('div');
  const operations = new Map();
  const hooks = undoHooks(ctx.gameId);
  const launchUndo = createUndoLauncher({ ...hooks, host: undoHost, onSettled: refresh });
  const operationDeps = { hooks, launchUndo, onSettled: refresh, onError: showError };

  const recovery = createRecovery(ctx, refresh);
  const onBlocked = (_reason, code) => recovery.showWhenPending(code);
  const installButton = createInstallArchive({
    ...operationDeps,
    ctx,
    onFomod: showFomod,
    onBlocked,
  });
  const packButton = createPackImport({ ctx, undoHost, status, onSettled: refresh, onBlocked });
  const updateAll = createUpdateAll({
    ctx,
    updates: () => state.result.updates,
    status,
    onSettled: refresh,
  });
  const header = createHeader(ctx, installations, () => state.page);
  const hold = () => profiles.hold();
  const health = ctx.path
    ? createHealth(ctx, { hooks, launchUndo, hold, onChanged: refresh, onPending: recovery.show })
    : null;
  if (health) {
    header.actions.append(health.button);
  }
  header.actions.append(createRecentMenu({ gameId: ctx.gameId, path: ctx.path, onChanged: refresh, undoHost }));
  const installedActions = element('div', 'modn-actions');
  installedActions.append(installButton.element, packButton.element, updateAll.element);

  const source = createModSource(ctx);
  const sidebar = createSidebar(changeFilters);
  const pager = createPager((page) => pageHref(ctx, state.page, { ...state.filters, page }));
  const count = element('p', 'modn-library__count');
  count.setAttribute('role', 'status');
  count.dataset.testid = 'library-count';
  const thumbnails = createThumbnails(ctx);
  const tileOptions = { onChanged: refresh, operations, undoHost, onPending: recovery.show };
  const grid = createModGrid(ctx, { ...tileOptions, hold, thumbnails });
  const results = element('div', 'modn-library__results');
  const toolbar = element('div', 'modn-library__toolbar');
  toolbar.append(count, sidebar.sort);
  results.append(toolbar, grid.element, pager.element);
  const listing = element('div', 'modn-library__listing');
  listing.append(sidebar.element, results);
  const suggestion = createSuggestionHost(ctx, {
    hooks,
    launchUndo,
    hasPackages: () => state.result.game.installed > 0,
    onAnswered: refresh,
    signal,
  });
  const collections = ctx.path ? createCollectionsCard(ctx, { ...operationDeps, onBlocked }) : null;
  const profiles = createProfiles(ctx, {
    onSwitched: refresh,
    onActive: header.showProfile,
    onPending: recovery.show,
  });
  const navigation = createPageNavigation(ctx, gameLabel(ctx.gameId));
  const summary = createSummary(ctx);
  const rows = createHomeRows(ctx, source);
  const online = createOnline(ctx, {
    onChange: changeFilters,
    hrefOf: (number) => pageHref(ctx, 'online', { ...state.filters, page: number }),
    signal,
  });
  const page = element('section', 'modn-library__page');
  onViewAbort(signal, () => {
    if (mounted === followRoute) {
      mounted = null;
    }
    installButton.destroy();
    packButton.destroy();
    collections?.destroy();
    suggestion.destroy();
    thumbnails.destroy();
    online.destroy();
    sidebar.destroy();
    rows.destroy();
    profiles.destroy();
    health?.destroy();
    for (const entry of operations.values()) {
      entry.button.destroy();
    }
    operations.clear();
  });

  const back = element('a', 'modn-link', 'Back to games');
  back.href = '#/';
  back.dataset.testid = 'back-to-home';
  view.append(header.element);

  if (signal?.aborted) {
    return;
  }
  if (!ctx.path) {
    status.textContent = 'Choose an installation first.';
    view.append(status, installationList(installations, ctx), back);
    root.append(view);
    return;
  }

  view.append(
    health.panel,
    navigation.element,
    status,
    recovery.element,
    undoHost,
    fomodHost,
    suggestion.element,
    page,
    back,
  );
  root.append(view);
  mountPage();
  followFilters();
  mounted = followRoute;
  void offerOnline();
  if (ctx.nxm) {
    void openNxmDirect(ctx.nxm, { ...operationDeps, ctx, host: fomodHost, signal });
  }

  function followRoute(next) {
    const sameView = next.gameId === ctx.gameId && next.path === ctx.path;
    if (!sameView || (next.nxm && next.nxm !== ctx.nxm)) {
      return false;
    }
    const filters = next.filters || noFilters();
    const sameList = next.page === state.page && filters.page === state.filters.page;
    state.filters = filters;
    if (next.page !== state.page) {
      state.page = next.page;
      clearList();
      mountPage();
    }
    navigation.select(state.page, filters);
    followFilters();
    if (!sameList) {
      navigation.heading.focus();
    }
    void showMods();
    return true;
  }

  function followFilters() {
    if (state.page === 'online') {
      sidebar.stopTyping();
      void online.show(state.filters);
    } else {
      online.leave();
      sidebar.follow(state.filters, state.page === 'browse');
    }
  }

  async function offerOnline() {
    const { provider } = await onlineSource({ gameId: ctx.gameId }).catch(() => ({}));
    if (provider && !signal?.aborted) {
      online.setSite(provider.name);
      navigation.offerOnline(provider.name);
    }
  }

  function changeFilters(change, typing) {
    const filters = { ...state.filters, page: 1, ...change };
    const href = pageHref(ctx, state.page, filters);
    state.filters = filters;
    if (!typing) {
      window.location.hash = href;
      return;
    }
    window.history.replaceState(null, '', href);
    navigation.select(state.page, filters);
    void showMods();
  }

  function mountPage() {
    navigation.select(state.page, state.filters);
    const content = {
      home: [summary.element, rows.element],
      browse: [listing],
      online: [online.element],
      installed: [installedActions, listing],
      collections: [collections.element],
      profiles: [profiles.element],
    }[state.page];
    page.replaceChildren(navigation.heading, ...content);
    if (state.page === 'profiles') {
      void profiles.opened();
    }
  }

  function showError(message) {
    status.textContent = message;
    status.classList.add('modn-status--error');
  }

  function clearError() {
    if (status.classList.contains('modn-status--error')) {
      status.classList.remove('modn-status--error');
      status.textContent = '';
    }
  }

  function showFomod(schema, archive) {
    fomodHost.replaceChildren(
      createFomodSheet(schema, archive, ctx, {
        hooks,
        launchUndo,
        onDone: async () => {
          fomodHost.replaceChildren();
          await refresh();
        },
        onError: showError,
      }),
    );
  }

  function clearList() {
    state.shown = null;
    count.textContent = '';
    grid.clear();
    pager.show(1, 1);
  }

  function show(result) {
    state.result = result;
    state.shown = state.filters;
    summary.show(result);
    updateAll.sync();
    if (state.page === 'browse' || state.page === 'installed') {
      const shown =
        state.page === 'installed' ? { ...state.filters, state: 'installed' } : state.filters;
      sidebar.offer(state.filters, result);
      count.textContent = countText(result);
      grid.show(result.models, shown);
      pager.show(result.page, result.pages);
    }
    if (state.page === 'home') {
      void rows.show(result.sorts);
    }
  }

  async function showMods() {
    const token = ++state.loadToken;
    const kept = source.kept(state.page, state.filters);
    if (kept) {
      clearError();
      stopLoading();
      show(kept);
      return;
    }
    grid.element.setAttribute('aria-busy', 'true');
    clearError();
    if (status.textContent === '') {
      status.textContent = LOADING;
    }
    try {
      const result = await source.load(state.page, state.filters);
      if (token !== state.loadToken || signal?.aborted) {
        return;
      }
      stopLoading();
      show(result);
    } catch (error) {
      if (token !== state.loadToken || signal?.aborted) {
        return;
      }
      stopLoading();
      if (state.shown !== state.filters) {
        clearList();
      }
      showError(messageFor(error));
      recovery.showWhenPending(error?.code);
    }
  }

  function stopLoading() {
    grid.element.removeAttribute('aria-busy');
    if (status.textContent === LOADING) {
      status.textContent = '';
    }
  }

  async function refresh() {
    if (!signal?.aborted) {
      source.clear();
      await Promise.all([showMods(), profiles.load()]);
    }
    if (!signal?.aborted) {
      void health.check();
    }
  }

  await refresh();
  if (signal?.aborted) {
    return;
  }
  await suggestion.check();
  if (signal?.aborted) {
    return;
  }
  await collections.load();
}
