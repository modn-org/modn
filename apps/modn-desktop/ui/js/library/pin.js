import { setPin } from '../api.js';
import { messageFor } from '../messages.js';
import { showToast } from '../toast.js';
import { element } from './dom.js';

/**
 * A Pin or Unpin button for one managed package. A pin keeps the package out
 * of updates; it changes manager state only, so it needs no confirmation.
 * A write blocked by a pending transaction hands off to `onPending`, which
 * offers Recover, just like the other write buttons.
 * @param {{id: string, pinned?: boolean}} installed
 * @param {string} name
 * @param {{gameId: string, path: string}} ctx
 * @param {(change: {hadFocus: boolean}) => void|Promise<void>} onChanged
 * @param {(() => void)|null} [onPending]
 * @param {() => boolean} [isBusy] whether the button stays disabled after its write
 * @returns {HTMLButtonElement}
 */
export function createPinButton(
  installed,
  name,
  ctx,
  onChanged,
  onPending = null,
  isBusy = () => false,
) {
  const pinned = installed.pinned === true;
  const button = element('button', 'modn-button modn-button--quiet', pinned ? 'Unpin' : 'Pin');
  button.type = 'button';
  button.dataset.testid = pinned ? 'tile-unpin' : 'tile-pin';
  button.setAttribute(
    'aria-label',
    pinned ? `Allow updates of ${name}` : `Keep ${name} at this version`,
  );
  button.addEventListener('click', async () => {
    const hadFocus = document.activeElement === button;
    button.disabled = true;
    try {
      await setPin({
        gameId: ctx.gameId,
        path: ctx.path,
        packageId: installed.id,
        pinned: !pinned,
      });
      showToast(pinned ? `${name} unpinned` : `${name} pinned`);
      await onChanged({ hadFocus });
    } catch (error) {
      if (error && error.code === 'PENDING_TRANSACTION' && onPending) {
        onPending();
      } else {
        showToast(messageFor(error));
      }
    } finally {
      button.disabled = isBusy();
    }
  });
  return button;
}
