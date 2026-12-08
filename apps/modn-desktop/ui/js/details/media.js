import { loadMedia } from '../api.js';
import { messageFor } from '../messages.js';
import { element } from './dom.js';

/**
 * Authors and tags of a catalog entry, as one line.
 * @param {Object|null} entry
 * @returns {string}
 */
export function creditsOf(entry) {
  if (!entry || typeof entry !== 'object') {
    return '';
  }
  const names = (list) =>
    Array.isArray(list) ? list.filter((item) => typeof item === 'string') : [];
  const authors = names(entry.authors);
  const tags = names(entry.tags);
  return [
    authors.length ? `By ${authors.join(', ')}` : '',
    tags.length ? tags.map((tag) => `#${tag}`).join(' ') : '',
  ]
    .filter(Boolean)
    .join(' · ');
}

/**
 * The image gallery of a mod. Modn downloads the pinned images only when the
 * user asks, and the webview reads them from the `modn-media` protocol.
 * @param {{gameId: string, modId: string}} ctx
 */
export function createMediaSection(ctx) {
  const section = element('section', 'modn-details__media');
  section.dataset.testid = 'details-media';
  section.hidden = true;
  const show = element('button', 'modn-button modn-button--secondary', 'Show images');
  show.type = 'button';
  show.dataset.testid = 'show-media';
  const gallery = element('div', 'modn-details__gallery');
  const note = element('p', 'modn-muted');
  note.dataset.testid = 'media-note';
  section.append(show, gallery, note);

  show.addEventListener('click', async () => {
    show.disabled = true;
    note.textContent = 'Downloading images…';
    try {
      const answer = await loadMedia({ gameId: ctx.gameId, modId: ctx.modId });
      const files = Array.isArray(answer) ? answer : [];
      if (files.length === 0) {
        gallery.replaceChildren();
        show.hidden = true;
        note.textContent = 'No images available for this mod.';
        return;
      }
      gallery.replaceChildren(
        ...files.map((file) => {
          const image = element('img', 'modn-details__image');
          image.src = file.src;
          image.alt = `${ctx.modId} image ${Number(file.index) + 1}`;
          image.loading = 'lazy';
          return image;
        }),
      );
      show.hidden = true;
      note.textContent = '';
    } catch (error) {
      note.textContent = messageFor(error);
      show.disabled = false;
    }
  });

  return {
    element: section,
    /** @param {Object|null} entry */
    show(entry) {
      section.hidden = !(entry && Array.isArray(entry.media) && entry.media.length > 0);
    },
  };
}
