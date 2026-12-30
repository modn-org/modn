import { installCollection, listCollections } from '../api.js';
import { createOperationButton } from '../op-button.js';
import { messageFor } from '../messages.js';
import { element } from './dom.js';
import { collectionHref } from './pages.js';

function row(collection, ctx, options) {
  const item = element('li', 'modn-collections__item');
  item.dataset.testid = `collection-${collection.bucket}-${collection.id}`;
  const text = element('div', 'modn-collections__text');
  const name = element('a', 'modn-link', collection.name || collection.id);
  name.href = collectionHref(ctx, collection.bucket, collection.id);
  name.dataset.testid = `collection-open-${collection.bucket}-${collection.id}`;
  text.append(name);
  text.append(element('span', 'modn-tag', collection.bucket));
  const count = Array.isArray(collection.mods) ? collection.mods.length : 0;
  text.append(element('span', 'modn-muted', ` ${count} mods`));
  if (collection.summary) {
    text.append(element('p', 'modn-muted', collection.summary));
  }
  const install = createOperationButton({
    ...options.hooks,
    launchUndo: options.launchUndo,
    label: 'Install collection',
    action: 'Install',
    testId: `collection-install-${collection.bucket}-${collection.id}`,
    ariaLabel: `Install the collection ${collection.name || collection.id} from ${collection.bucket}`,
    ask: true,
    prepare: async () => ({}),
    run: ({ runId, approvals }) =>
      installCollection({
        gameId: ctx.gameId,
        path: ctx.path,
        bucket: collection.bucket,
        collection: collection.id,
        skip: [],
        allowNativeInjector: approvals.native,
        allowExecutables: approvals.executables,
        runId,
      }),
    onSettled: options.onSettled,
    onError: options.onError,
    onBlocked: options.onBlocked,
  });
  item.append(text, install.element);
  return { item, install };
}

/**
 * The collections of every bucket for the game, each with one-click install.
 * Unlike the first-install suggestion, this list includes community buckets;
 * Modn never suggests their collections.
 * @param {{gameId: string, path: string}} ctx
 * @param {{hooks: Object, launchUndo: Function,
 *   onSettled: () => void|Promise<void>, onError?: (message: string) => void,
 *   onBlocked?: (reason: string, code: string) => void}} options
 * @returns {{element: HTMLElement, load: () => Promise<void>,
 *   destroy: () => void}}
 */
export function createCollectionsCard(ctx, options) {
  const card = element('section', 'modn-card modn-collections');
  card.dataset.testid = 'library-collections';
  card.setAttribute('aria-label', 'Collections');
  card.append(element('p', 'modn-muted', 'Loading collections…'));
  const buttons = [];
  let destroyed = false;

  function clear() {
    for (const button of buttons.splice(0)) {
      button.destroy();
    }
  }

  function destroy() {
    destroyed = true;
    clear();
  }

  async function load() {
    let collections = [];
    let failure = '';
    try {
      const answer = await listCollections({ gameId: ctx.gameId });
      collections = Array.isArray(answer) ? answer : [];
    } catch (error) {
      failure = messageFor(error);
    }
    if (destroyed) {
      return;
    }
    clear();
    if (failure) {
      const text = `The collections did not load. ${failure}`;
      card.replaceChildren(element('p', 'modn-status modn-status--error', text));
      return;
    }
    const list = element('ul', 'modn-collections__list');
    for (const collection of collections) {
      const entry = row(collection, ctx, options);
      buttons.push(entry.install);
      list.append(entry.item);
    }
    card.replaceChildren(
      collections.length > 0
        ? list
        : element('p', 'modn-muted', 'The selected buckets offer no collection for this game.'),
    );
  }

  return { element: card, load, destroy };
}
