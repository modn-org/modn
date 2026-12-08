import { nxmHandlerStatus, setNxmHandler } from '../api/nxm.js';
import { messageFor } from '../messages.js';
import { element } from './dom.js';

const STATUS_BY_HANDLER = {
  modn: 'modn',
  other_program: 'other',
  unset: 'unset',
};

const NOTE_BY_STATUS = {
  modn: '',
  other: 'Another program opens nxm:// links now.',
  unset: '',
};

const UNKNOWN_NOTE = 'Modn could not read the nxm:// handler. Retry to check again.';

function statusOf(handler) {
  return STATUS_BY_HANDLER[handler] ?? 'unknown';
}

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
  const retry = element('button', 'modn-button modn-button--quiet', 'Retry');
  retry.type = 'button';
  retry.dataset.testid = 'nxm-handler-retry';
  retry.setAttribute('aria-label', 'Check the nxm:// handler again');
  retry.hidden = true;
  card.append(label, note, retry);

  let handlerStatus = 'unknown';

  function render(next, message = '') {
    handlerStatus = next;
    box.checked = next === 'modn';
    box.disabled = next === 'unknown';
    retry.hidden = next !== 'unknown';
    note.textContent = next === 'unknown' ? message || UNKNOWN_NOTE : NOTE_BY_STATUS[next];
  }

  async function load() {
    box.disabled = true;
    retry.disabled = true;
    note.textContent = 'Checking the nxm:// handler…';
    try {
      const answer = await status();
      render(statusOf(answer.handler));
    } catch (error) {
      handlerStatus = 'unknown';
      render('unknown', `${messageFor(error)} ${UNKNOWN_NOTE}`);
    } finally {
      retry.disabled = false;
    }
  }

  retry.addEventListener('click', () => {
    void load();
  });

  box.addEventListener('change', async () => {
    const register = box.checked;
    box.disabled = true;
    try {
      const answer = await set({ register });
      render(statusOf(answer.handler));
      if (answer.message) {
        note.textContent = answer.message;
      }
    } catch (error) {
      box.checked = handlerStatus === 'modn';
      box.disabled = handlerStatus === 'unknown';
      note.textContent = messageFor(error);
    }
  });

  card.ready = load();
  return card;
}
