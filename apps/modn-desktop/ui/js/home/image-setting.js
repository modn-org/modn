import { autoImages, setAutoImages } from '../api.js';
import { messageFor } from '../messages.js';
import { element } from './dom.js';

const NOTE =
  'Modn downloads each image from the host that the mod author chose. '
  + 'That host sees your IP address. When this is off, Modn downloads images only '
  + 'after you select Show images.';

/**
 * The setting that lets the Library download mod images without a click.
 * @returns {HTMLElement}
 */
export function createImageSetting() {
  const card = element('section', 'modn-card modn-home__setting');
  card.dataset.testid = 'image-setting';
  card.setAttribute('aria-label', 'Mod images');
  const label = element('label', 'modn-home__toggle');
  const box = document.createElement('input');
  box.type = 'checkbox';
  box.dataset.testid = 'auto-images';
  box.disabled = true;
  label.append(box, element('span', undefined, ' Show mod images automatically'));
  const problem = element('p', 'modn-muted');
  problem.dataset.testid = 'auto-images-problem';
  problem.setAttribute('role', 'status');
  card.append(label, element('p', 'modn-muted', NOTE), problem);

  async function settle(request, fallback) {
    box.disabled = true;
    problem.textContent = '';
    try {
      const { enabled } = await request;
      box.checked = enabled === true;
    } catch (error) {
      box.checked = fallback;
      problem.textContent = messageFor(error);
    } finally {
      box.disabled = false;
    }
  }

  box.addEventListener('change', () => {
    void settle(setAutoImages({ enabled: box.checked }), !box.checked);
  });
  card.ready = settle(autoImages(), false);
  return card;
}
