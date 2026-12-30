import { autoImages, cancelThumbnails, loadCollectionImage } from '../api.js';
import { newRunId } from '../api/invoke.js';
import { element, initials } from '../library/dom.js';
import { messageFor } from '../messages.js';

/**
 * The picture of a collection. It loads on its own while automatic images are
 * on, and after a click while they are off.
 * @param {{gameId: string, bucket: string, collectionId: string}} ctx
 * @returns {{element: HTMLElement, show: (collection: Object) => Promise<void>,
 *   destroy: () => void}}
 */
export function createCollectionImage(ctx) {
  const view = element('div', 'modn-collection__media');
  const art = element('div', 'modn-tile__art modn-collection__art');
  art.dataset.testid = 'collection-art';
  art.setAttribute('aria-hidden', 'true');
  const button = element('button', 'modn-button modn-button--secondary', 'Show image');
  button.type = 'button';
  button.dataset.testid = 'collection-show-image';
  button.hidden = true;
  const note = element('p', 'modn-muted');
  note.setAttribute('role', 'status');
  note.hidden = true;
  view.append(art, button, note);

  let current = null;
  let batchId = null;

  function stopBatch() {
    if (batchId) {
      cancelThumbnails({ batchId }).catch(() => {});
      batchId = null;
    }
  }

  function explain(text) {
    note.textContent = text;
    note.hidden = false;
  }

  async function load() {
    const wanted = current;
    const id = newRunId();
    batchId = id;
    button.hidden = true;
    note.hidden = true;
    try {
      const [file] = await loadCollectionImage({
        gameId: ctx.gameId,
        bucket: ctx.bucket,
        collection: ctx.collectionId,
        batchId: id,
      });
      if (!file || current !== wanted) {
        return;
      }
      const image = element('img', 'modn-tile__image');
      image.alt = '';
      image.addEventListener('load', () => art.replaceChildren(image));
      image.addEventListener('error', () => explain('Modn could not show this image.'));
      image.src = file.src;
    } catch (error) {
      if (current === wanted) {
        explain(messageFor(error));
        button.hidden = false;
      }
    } finally {
      if (batchId === id) {
        batchId = null;
      }
    }
  }

  button.addEventListener('click', () => void load());

  return {
    element: view,
    async show({ name, image }) {
      const wanted = JSON.stringify([name, image]);
      if (current === wanted) {
        return;
      }
      stopBatch();
      current = wanted;
      button.hidden = true;
      note.hidden = true;
      art.replaceChildren(element('span', 'modn-tile__initials', initials(name)));
      if (!image) {
        return;
      }
      const { enabled } = await autoImages().catch(() => ({ enabled: false }));
      if (current !== wanted) {
        return;
      }
      if (enabled === true) {
        await load();
      } else {
        button.hidden = false;
      }
    },
    destroy() {
      current = null;
      stopBatch();
    },
  };
}
