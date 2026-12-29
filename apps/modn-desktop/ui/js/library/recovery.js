import { recover } from '../api.js';
import { messageFor } from '../messages.js';
import { showToast } from '../toast.js';
import { element } from './dom.js';

export function createRecovery(ctx, onRecovered) {
  const host = element('div', 'modn-actions');
  host.hidden = true;

  function show() {
    const button = element('button', 'modn-button', 'Recover');
    button.type = 'button';
    button.dataset.testid = 'library-recover';
    button.setAttribute('aria-label', 'Recover the interrupted operation');
    button.addEventListener('click', async () => {
      button.disabled = true;
      try {
        const result = await recover({ gameId: ctx.gameId });
        host.hidden = true;
        host.replaceChildren();
        showToast(`Recovered ${result?.recovered ?? 0} interrupted operations`);
        await onRecovered();
      } catch (error) {
        button.disabled = false;
        showToast(messageFor(error));
      }
    });
    host.replaceChildren(
      element('p', 'modn-muted', messageFor('PENDING_TRANSACTION')),
      button,
    );
    host.hidden = false;
  }

  function showWhenPending(code) {
    if (code === 'PENDING_TRANSACTION') {
      show();
    }
  }

  return { element: host, show, showWhenPending };
}
