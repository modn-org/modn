import { disableMod, enableMod } from '../api.js';
import { messageFor } from '../messages.js';
import { showToast } from '../toast.js';
import { element } from './dom.js';

/**
 * Whether the active profile uses an installed mod. A mod that only another
 * profile has is off too.
 * @param {{enabled?: boolean}|null} installed
 * @returns {boolean}
 */
export function isDisabled(installed) {
  return installed?.enabled === false;
}

/**
 * An Enable or Disable button for one managed package. The button changes the
 * files of the mod in the game and keeps the mod in Modn.
 * @param {{id: string, enabled?: boolean}} installed
 * @param {string} name
 * @param {{gameId: string, path: string}} ctx
 * @param {{onChanged: (change: {hadFocus: boolean}) => void|Promise<void>, onPending?: (() => void)|null,
 *   isBusy?: () => boolean, hold?: () => () => void}} options `hold` runs before
 *   the change, and the function that it returns runs after it
 * @returns {HTMLButtonElement}
 */
export function createEnableButton(installed, name, ctx, {
  onChanged,
  onPending = null,
  isBusy = () => false,
  hold = () => () => {},
}) {
  const enabled = isDisabled(installed);
  const label = enabled ? 'Enable' : 'Disable';
  const button = element('button', `modn-button${enabled ? '' : ' modn-button--quiet'}`, label);
  button.type = 'button';
  button.dataset.testid = enabled ? 'mod-enable' : 'mod-disable';
  button.setAttribute('aria-label', `${label} ${name}`);
  button.addEventListener('click', async () => {
    const hadFocus = document.activeElement === button;
    const release = hold();
    button.disabled = true;
    try {
      const target = { ...ctx, packageId: installed.id };
      const changed = enabled ? await enableMod(target) : await disableMod({ ...target, name });
      if (changed === null) {
        return;
      }
      showToast(`${name} ${enabled ? 'enabled' : 'disabled'}`);
      await onChanged({ hadFocus });
    } catch (error) {
      if (error?.code === 'PENDING_TRANSACTION' && onPending) {
        onPending();
      } else {
        showToast(messageFor(error));
      }
    } finally {
      release();
      button.disabled = isBusy();
      if (hadFocus && document.activeElement === document.body) {
        button.focus();
      }
    }
  });
  return button;
}
