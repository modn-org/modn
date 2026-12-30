import { catalog, installCollection, listCollections, listPackages } from './api.js';
import { createCollectionImage } from './collection/image.js';
import { membersOf, skippedBy, stateText } from './collection/members.js';
import { element, initials, onViewAbort } from './library/dom.js';
import { collectionHref, pageHref, rememberPage } from './library/pages.js';
import { createRecovery } from './library/recovery.js';
import { createThumbnails } from './library/thumbnails.js';
import { createTile, createUndoLauncher, undoHooks } from './library/tile.js';
import { messageFor } from './messages.js';
import { createOperationButton } from './op-button.js';

function unavailableTile(id, bucket) {
  const tile = element('li', 'modn-card modn-tile');
  tile.dataset.testid = `mod-tile-${id}`;
  const art = element('div', 'modn-tile__art');
  art.setAttribute('aria-hidden', 'true');
  art.append(element('span', 'modn-tile__initials', initials(id)));
  const body = element('div', 'modn-tile__body');
  body.append(
    element('span', 'modn-tile__name', id),
    element('p', 'modn-muted', `The bucket ${bucket} does not publish this mod.`),
    element('p', 'modn-tile__state', 'Unavailable'),
  );
  tile.append(art, body);
  return tile;
}

/**
 * The page of one collection: its picture, name, summary and bucket, one
 * install for every missing mod, and a tile for each mod.
 * @param {HTMLElement} root
 * @param {{gameId: string, bucket: string, collectionId: string, path: string}} ctx
 * @param {AbortSignal} [signal]
 */
export async function render(root, ctx, signal) {
  rememberPage(ctx, collectionHref(ctx, ctx.bucket, ctx.collectionId));
  const view = element('div', 'modn-view modn-collection');
  view.dataset.testid = 'collection-page';
  const back = element('a', 'modn-link', '← Collections');
  back.href = pageHref(ctx, 'collections');
  back.dataset.testid = 'collection-back';

  const image = createCollectionImage(ctx);
  const header = element('header', 'modn-collection__header');
  const titles = element('div', 'modn-row__text');
  const title = element('h1', 'modn-details__title', ctx.collectionId);
  const summary = element('p', 'modn-muted');
  const facts = element('p', 'modn-muted');
  facts.dataset.testid = 'collection-facts';
  titles.append(title, summary, facts);
  header.append(image.element, titles);

  const status = element('p', 'modn-status', 'Loading the collection…');
  status.dataset.testid = 'collection-status';
  status.setAttribute('role', 'status');
  const undoHost = element('div', 'modn-actions');
  const recovery = createRecovery(ctx, refresh);
  const bar = element('section', 'modn-card modn-details__bar');
  bar.setAttribute('aria-label', 'Install this collection');
  bar.hidden = true;
  const state = element('p', 'modn-details__state');
  state.dataset.testid = 'collection-state';
  const grid = element('ul', 'modn-grid modn-library__grid');
  grid.dataset.testid = 'collection-mods';
  grid.setAttribute('aria-label', 'Mods of this collection');
  view.append(back, header, status, recovery.element, undoHost, bar, grid);
  root.append(view);

  const thumbnails = createThumbnails(ctx);
  const operations = new Map();
  const hooks = undoHooks(ctx.gameId);
  let members = [];
  let blockedAt = null;
  let latest = 0;

  const install = createOperationButton({
    ...hooks,
    launchUndo: createUndoLauncher({ ...hooks, host: undoHost, onSettled: refresh }),
    label: 'Install all',
    action: 'Install',
    testId: 'collection-install',
    ariaLabel: 'Install all mods of this collection',
    ask: true,
    run: ({ runId, approvals }) =>
      installCollection({
        gameId: ctx.gameId,
        path: ctx.path,
        bucket: ctx.bucket,
        collection: ctx.collectionId,
        skip: skippedBy(members),
        allowNativeInjector: approvals.native,
        allowExecutables: approvals.executables,
        runId,
      }),
    onSettled: refresh,
    onError: showError,
    onBlocked: (_reason, code) => recovery.showWhenPending(code),
    onStateChange: (name) => {
      blockedAt = name === 'blocked' ? latest : null;
    },
  });
  bar.append(state, install.element);
  onViewAbort(signal, () => {
    thumbnails.destroy();
    image.destroy();
    install.destroy();
    for (const entry of operations.values()) {
      entry.button.destroy();
    }
  });

  function showError(message) {
    status.textContent = message;
    status.classList.add('modn-status--error');
  }

  function showMembers(turn) {
    state.textContent = stateText(members);
    if (blockedAt !== null && blockedAt < turn) {
      install.reset();
    }
    install.setExternalDisabled(skippedBy(members).length === members.length);
    bar.hidden = false;
    const options = { onChanged: refresh, operations, undoHost, onPending: recovery.show, thumbnails };
    thumbnails.reset();
    grid.replaceChildren(
      ...members.map(({ id, model }) =>
        model ? createTile(model, ctx, options) : unavailableTile(id, ctx.bucket),
      ),
    );
  }

  async function read() {
    const installation = { gameId: ctx.gameId, path: ctx.path };
    const [collections, entries, packages] = await Promise.all([
      listCollections({ gameId: ctx.gameId }),
      catalog(installation),
      listPackages(installation),
    ]);
    const collection = collections.find(
      ({ bucket, id }) => bucket === ctx.bucket && id === ctx.collectionId,
    );
    return { collection, entries, packages };
  }

  async function refresh() {
    if (signal?.aborted) {
      return;
    }
    const turn = ++latest;
    const isOld = () => signal?.aborted || turn !== latest;
    try {
      const { collection, entries, packages } = await read();
      if (isOld()) {
        return;
      }
      if (!collection) {
        showError('The selected buckets do not have this collection.');
        return;
      }
      status.classList.remove('modn-status--error');
      status.textContent = '';
      title.textContent = collection.name;
      summary.textContent = collection.summary || '';
      members = membersOf(collection, entries, packages);
      const count = members.length === 1 ? '1 mod' : `${members.length} mods`;
      facts.textContent = `${count} from the bucket ${collection.bucket}`;
      showMembers(turn);
      void image.show(collection);
    } catch (error) {
      if (!isOld()) {
        showError(messageFor(error));
        recovery.showWhenPending(error?.code);
      }
    }
  }

  if (!ctx.path) {
    showError('Choose an installation first.');
    return;
  }
  await refresh();
}
