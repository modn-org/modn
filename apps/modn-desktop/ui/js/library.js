import { catalog, featuredCollection, listInstallations, listPackages } from './api.js';
import { messageFor } from './messages.js';
import { createBrowseControls } from './library/browse.js';
import { createCollectionsCard } from './library/collections.js';
import { mergeLibrary, tagsOf, viewModels, visibleModels } from './library/data.js';
import { element, installationList, onViewAbort } from './library/dom.js';
import { createFomodSheet } from './library/fomod.js';
import { createModGrid } from './library/grid.js';
import { createHeader } from './library/header.js';
import { createInstallArchive } from './library/install-archive.js';
import { openNxmDirect } from './library/nxm-direct.js';
import { createPackImport } from './library/pack-import.js';
import { createPageNavigation } from './library/pages.js';
import { createRecentMenu } from './library/recent.js';
import { createRecovery } from './library/recovery.js';
import { createSuggestionHost } from './library/suggestion-host.js';
import { createSummary } from './library/summary.js';
import { createThumbnails } from './library/thumbnails.js';
import { createUndoLauncher, undoHooks } from './library/tile.js';
import { gameLabel } from './home/data.js';
import { createFilterTabs, createSearch } from './library/toolbar.js';
import { createUpdateAll } from './library/update-all.js';

let mounted = null;

/**
 * Shows another page of the mounted game. The view, its running operations
 * and an open wizard or review stay.
 * @param {{gameId: string, path: string, page: import('./library/pages.js').PageId,
 *   nxm?: string|null}} ctx
 * @returns {boolean} false when the route needs a new view
 */
export function showPage(ctx) {
  return mounted !== null && mounted(ctx);
}

/**
 * Library view: one game installation with its Home, Browse, Installed and
 * Collections pages and one-click operations.
 * @param {HTMLElement} root
 * @param {{gameId: string, path: string, page: import('./library/pages.js').PageId,
 *   nxm?: string|null}} ctx
 * @param {AbortSignal} [signal]
 */
export async function render(root, ctx, signal) {
  if (signal?.aborted) {
    return;
  }
  const state = {
    entries: [],
    packages: [],
    page: ctx.page,
    filter: 'all',
    query: '',
    loadToken: 0,
    loaded: false,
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
    models: () => mergeLibrary(state.entries, state.packages),
    status,
    onSettled: refresh,
  });
  const header = createHeader(ctx, installations, () => state.page);
  header.actions.append(createRecentMenu({ gameId: ctx.gameId, onChanged: refresh, undoHost }));
  const installedActions = element('div', 'modn-actions');
  installedActions.append(installButton.element, packButton.element, updateAll.element);

  const tabs = createFilterTabs((id) => {
    state.filter = id;
    renderGrid();
  });
  const search = createSearch((query) => {
    state.query = query;
    renderGrid();
  });
  const browse = createBrowseControls(() => renderGrid());
  const toolbar = element('div', 'modn-library__toolbar');
  const thumbnails = createThumbnails(ctx);
  const tileOptions = { onChanged: refresh, operations, undoHost, onPending: recovery.show };
  const grid = createModGrid(ctx, { ...tileOptions, thumbnails });
  const suggestion = createSuggestionHost(ctx, {
    hooks,
    launchUndo,
    hasPackages: () => state.packages.length > 0,
    onAnswered: refresh,
    signal,
  });
  const collections = ctx.path ? createCollectionsCard(ctx, { ...operationDeps, onBlocked }) : null;
  const navigation = createPageNavigation(ctx, gameLabel(ctx.gameId));
  const summary = createSummary(ctx);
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
  tabs.setFilter('all');
  mountPage();
  mounted = followRoute;
  if (ctx.nxm) {
    void openNxmDirect(ctx.nxm, { ...operationDeps, ctx, host: fomodHost, signal });
  }

  function followRoute(next) {
    const sameView = next.gameId === ctx.gameId && next.path === ctx.path;
    if (!sameView || (next.nxm && next.nxm !== ctx.nxm)) {
      return false;
    }
    state.page = next.page;
    mountPage();
    navigation.heading.focus();
    return true;
  }

  function mountPage() {
    navigation.select(state.page);
    toolbar.replaceChildren(
      ...(state.page === 'browse' ? [tabs.element, browse.element] : []),
      search.element,
    );
    const content = {
      home: [summary.element],
      browse: [toolbar, grid.element],
      installed: [installedActions, toolbar, grid.element],
      collections: [collections.element],
    }[state.page];
    page.replaceChildren(navigation.heading, ...content);
    renderGrid();
  }

  function showError(message) {
    status.textContent = message;
    status.classList.add('modn-status--error');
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

  function renderGrid() {
    const all = mergeLibrary(state.entries, state.packages);
    if (state.loaded) {
      summary.show(all);
    }
    if (state.page === 'installed') {
      const filter = 'installed';
      grid.show(visibleModels(all, filter, state.query), { filter, query: state.query });
      return;
    }
    const models = viewModels(all, browse.state.view, browse.state.featured);
    grid.show(visibleModels(models, state.filter, state.query, browse.state.tag), state);
  }

  async function refresh() {
    if (signal?.aborted) {
      return;
    }
    const token = ++state.loadToken;
    status.classList.remove('modn-status--error');
    status.textContent = 'Loading mods…';
    try {
      const [entries, packages] = await Promise.all([
        catalog({ gameId: ctx.gameId, path: ctx.path }),
        listPackages({ gameId: ctx.gameId, path: ctx.path }),
      ]);
      if (token !== state.loadToken || signal?.aborted) {
        return;
      }
      state.entries = Array.isArray(entries) ? entries : [];
      state.packages = Array.isArray(packages) ? packages : [];
      state.loaded = true;
      status.textContent = '';
      browse.setTags(tagsOf(mergeLibrary(state.entries, state.packages)));
      updateAll.sync();
      renderGrid();
    } catch (error) {
      if (token !== state.loadToken || signal?.aborted) {
        return;
      }
      showError(messageFor(error));
      recovery.showWhenPending(error?.code);
    }
  }

  featuredCollection({ gameId: ctx.gameId })
    .then((featured) => {
      if (signal?.aborted) {
        return;
      }
      const ids = (featured && Array.isArray(featured.mods) ? featured.mods : [])
        .map((mod) => mod.id)
        .filter((id) => typeof id === 'string');
      browse.setFeatured(ids);
    })
    .catch(() => {
      if (!signal?.aborted) {
        browse.setFeatured([]);
      }
    });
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
