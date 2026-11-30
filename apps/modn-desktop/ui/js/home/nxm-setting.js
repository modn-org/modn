import { nxmHandlerStatus, setNxmHandler } from '../api/nxm.js';
import { messageFor } from '../messages.js';
import { element } from './dom.js';

/**
 * The setting that makes Modn the `nxm://` handler for the current user, or
 * gives the scheme back to the previous handler.
 * @param {{status?: typeof nxmHandlerStatus, set?: typeof setNxmHandler}} [api]
 * @returns {HTMLElement}
 */
export function createNxmSetting(api = {}) {
  const status = api.status ?? nxmHandlerStatus;
  const set = api.set ?? setNxmHandler;
  const card = element('section', 'modn-card modn-home__setting');
  card.dataset.testid = 'nxm-setting';
  card.setAttribute('aria-label', 'Nexus Mods links');
  const label = element('label', 'modn-home__toggle');
  const box = document.createElement('input');
  box.type = 'checkbox';
  box.dataset.testid = 'nxm-handler';
  box.disabled = true;
  label.append(box, element('span', undefined, ' Open nxm:// links from Nexus Mods in Modn'));
  const note = element('p', 'modn-muted');
  note.dataset.testid = 'nxm-handler-note';
  note.setAttribute('role', 'status');
  card.append(label, note);

  function show(handler) {
    box.checked = handler === 'modn';
    note.textContent =
      handler === 'other_program' ? 'Another program opens nxm:// links now.' : '';
  }

  box.addEventListener('change', async () => {
    const register = box.checked;
    box.disabled = true;
    try {
      const answer = await set({ register });
      show(answer.handler);
      note.textContent = answer.message;
    } catch (error) {
      box.checked = !register;
      note.textContent = messageFor(error);
    } finally {
      box.disabled = false;
    }
  });

  card.ready = (async () => {
    try {
      show((await status()).handler);
    } catch (error) {
      note.textContent = messageFor(error);
    } finally {
      box.disabled = false;
    }
  })();
  return card;
}
