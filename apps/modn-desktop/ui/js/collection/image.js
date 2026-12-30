import { autoImages, loadCollectionImage } from '../api.js';
import { element, initials } from '../library/dom.js';
import { messageFor } from '../messages.js';

/**
 * The picture of a collection. It loads on its own while automatic images are
 * on, and after a click while they are off.
 * @param {{gameId: string, bucket: string, collectionId: string}} ctx
 * @returns {{element: HTMLElement, show: (collection: Object) => Promise<void>}}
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

  function explain(text) {
    note.textContent = text;
    note.hidden = false;
  }

  async function load() {
    button.hidden = true;
    note.hidden = true;
    try {
      const [file] = await loadCollectionImage({
        gameId: ctx.gameId,
        bucket: ctx.bucket,
        collection: ctx.collectionId,
      });
      if (!file) {
        return;
      }
      const image = element('img', 'modn-tile__image');
      image.alt = '';
      image.addEventListener('load', () => art.replaceChildren(image));
      image.addEventListener('error', () => explain('Modn could not show this image.'));
      image.src = file.src;
    } catch (error) {
      explain(messageFor(error));
      button.hidden = false;
    }
  }

  button.addEventListener('click', () => void load());

  return {
    element: view,
    async show({ name, image }) {
      art.replaceChildren(element('span', 'modn-tile__initials', initials(name)));
      if (!image) {
        return;
      }
      const { enabled } = await autoImages().catch(() => ({ enabled: false }));
      if (enabled === true) {
        await load();
      } else {
        button.hidden = false;
      }
    },
  };
}
