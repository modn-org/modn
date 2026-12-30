import { autoImages, cancelThumbnails, loadMedia, loadThumbnails } from '../api.js';
import { newRunId } from '../api/invoke.js';
import { initials } from '../library/dom.js';
import { messageFor } from '../messages.js';
import { element } from './dom.js';

function picturesOf({ bucket, media }) {
  return JSON.stringify([bucket, media]);
}

/**
 * The pictures of a mod: a large one, and small ones to choose from. The
 * first picture follows the automatic image setting. Modn downloads the other
 * ones only when the user asks. The webview reads each picture from the
 * `modn-media` protocol.
 * @param {{gameId: string, modId: string}} ctx
 * @returns {{element: HTMLElement,
 *   show: (entry: Object|null, name: string) => Promise<void>,
 *   destroy: () => void}}
 */
export function createMediaSection(ctx) {
  const section = element('section', 'modn-details__media');
  section.dataset.testid = 'details-media';
  section.setAttribute('aria-label', 'Images');
  section.tabIndex = -1;
  const stage = element('div', 'modn-details__stage modn-details__stage--empty');
  stage.dataset.testid = 'media-stage';
  const gallery = element('div', 'modn-details__gallery');
  gallery.dataset.testid = 'media-gallery';
  gallery.hidden = true;
  const more = element('button', 'modn-button modn-button--secondary', 'Show images');
  more.type = 'button';
  more.dataset.testid = 'show-media';
  more.hidden = true;
  const note = element('p', 'modn-muted');
  note.dataset.testid = 'media-note';
  note.setAttribute('role', 'status');
  section.append(stage, gallery, more, note);

  let name = ctx.modId;
  let current = null;
  let batchId = null;

  function stopBatch() {
    if (batchId) {
      cancelThumbnails({ batchId }).catch(() => {});
      batchId = null;
    }
  }

  function showPlaceholder() {
    const letters = element('span', 'modn-tile__initials', initials(name));
    letters.setAttribute('aria-hidden', 'true');
    stage.classList.add('modn-details__stage--empty');
    stage.replaceChildren(letters);
  }

  function showImage(src, alt) {
    const image = element('img', 'modn-details__image');
    image.alt = alt;
    image.addEventListener('error', () => {
      if (stage.contains(image)) {
        showPlaceholder();
        note.textContent = 'Modn could not show this image.';
      }
    });
    image.src = src;
    note.textContent = '';
    stage.classList.remove('modn-details__stage--empty');
    stage.replaceChildren(image);
  }

  function showGallery(files) {
    const thumbs = files.map(({ src }, index) => {
      const thumb = element('button', 'modn-details__thumb');
      thumb.type = 'button';
      thumb.setAttribute('aria-label', `Show image ${index + 1} of ${files.length}`);
      const image = element('img');
      image.src = src;
      image.alt = '';
      thumb.append(image);
      thumb.addEventListener('click', () => select(index));
      return thumb;
    });
    function select(index) {
      showImage(files[index].src, `${name}, image ${index + 1} of ${files.length}`);
      thumbs.forEach((thumb, position) => {
        thumb.classList.toggle('modn-details__thumb--current', position === index);
        thumb.setAttribute('aria-current', String(position === index));
      });
    }
    gallery.replaceChildren(...thumbs);
    gallery.hidden = files.length < 2;
    select(0);
  }

  async function firstImage(entry) {
    const { enabled } = await autoImages();
    if (enabled !== true || current !== entry) {
      return null;
    }
    const id = newRunId();
    batchId = id;
    try {
      const files = await loadThumbnails({
        gameId: ctx.gameId,
        mods: [{ bucket: entry.bucket, modId: ctx.modId }],
        batchId: id,
      });
      return files[0]?.src;
    } finally {
      if (batchId === id) {
        batchId = null;
      }
    }
  }

  more.addEventListener('click', async () => {
    const entry = current;
    const hadFocus = document.activeElement === more;
    more.disabled = true;
    note.textContent = 'Downloading images…';
    try {
      const files = await loadMedia({ gameId: ctx.gameId, bucket: entry.bucket, modId: ctx.modId });
      if (current !== entry) {
        return;
      }
      more.hidden = true;
      if (files.length === 0) {
        note.textContent = 'No images available for this mod.';
        return;
      }
      showGallery(files);
      if (hadFocus) {
        (files.length > 1 ? gallery.children[0] : section).focus();
      }
    } catch (error) {
      if (current === entry) {
        note.textContent = messageFor(error);
        more.disabled = false;
      }
    }
  });

  showPlaceholder();
  return {
    element: section,
    async show(entry, title) {
      const count = Array.isArray(entry?.media) ? entry.media.length : 0;
      if (current && entry && picturesOf(current) === picturesOf(entry)) {
        return;
      }
      stopBatch();
      current = entry;
      name = title;
      note.textContent = '';
      more.disabled = false;
      showPlaceholder();
      gallery.hidden = true;
      more.hidden = true;
      if (count === 0) {
        return;
      }
      const src = await firstImage(entry).catch(() => null);
      if (current !== entry) {
        return;
      }
      if (src) {
        showImage(src, `${name} image`);
      }
      more.textContent = src ? `Show all ${count} images` : 'Show images';
      more.hidden = Boolean(src) && count === 1;
    },
    destroy() {
      current = null;
      stopBatch();
    },
  };
}
