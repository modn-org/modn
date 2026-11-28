import { setPin } from '../api.js';
import { messageFor } from '../messages.js';
import { showToast } from '../toast.js';
import { element } from './dom.js';

/**
 * A Pin or Unpin button for one managed package. A pin keeps the package out
 * of updates; it changes manager state only, so it needs no confirmation.
 * @param {{id: string, pinned?: boolean}} installed
 * @param {string} name
 * @param {{gameId: string, path: string}} ctx
 * @param {() => void|Promise<void>} onChanged
 * @returns {HTMLButtonElement}
 */
export function createPinButton(installed, name, ctx, onChanged) {
  const pinned = installed.pinned === true;
  const button = element('button', 'modn-button modn-button--quiet', pinned ? 'Unpin' : 'Pin');
  button.type = 'button';
  button.dataset.testid = pinned ? 'tile-unpin' : 'tile-pin';
  button.setAttribute(
    'aria-label',
    pinned ? `Allow updates of ${name}` : `Keep ${name} at this version`,
  );
  button.addEventListener('click', async () => {
    button.disabled = true;
    try {
      await setPin({
        gameId: ctx.gameId,
        path: ctx.path,
        packageId: installed.id,
        pinned: !pinned,
      });
      showToast(pinned ? `${name} unpinned` : `${name} pinned`);
      await onChanged();
    } catch (error) {
      showToast(messageFor(error));
    } finally {
      button.disabled = false;
    }
  });
  return button;
}
