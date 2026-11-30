import { newRunId, update } from '../api.js';
import { messageFor } from '../messages.js';
import { showToast } from '../toast.js';
import { updatable } from './data.js';
import { element } from './dom.js';

/**
 * Update all: updates every unpinned installed mod that has a newer catalog
 * release, one after another. It stops at the first refusal and names the
 * mod, so the user can update that mod from its tile, where an approval ask
 * can cover native code or executables.
 * @param {{
 *   ctx: {gameId: string, path: string},
 *   models: () => import('./data.js').LibraryModel[],
 *   status: HTMLElement,
 *   onSettled: () => Promise<void>,
 * }} options
 * @returns {{element: HTMLButtonElement, sync: () => void}}
 */
export function createUpdateAll({ ctx, models, status, onSettled }) {
  const button = element('button', 'modn-button modn-button--secondary', 'Update all');
  button.type = 'button';
  button.dataset.testid = 'library-update-all';
  let running = false;

  function sync() {
    const count = updatable(models()).length;
    button.disabled = running || count === 0;
    button.setAttribute(
      'aria-label',
      count === 0 ? 'Every mod is up to date' : `Update ${count} mods`,
    );
  }

  button.addEventListener('click', async () => {
    const list = updatable(models());
    if (running || list.length === 0) {
      return;
    }
    running = true;
    sync();
    status.classList.remove('modn-status--error');
    let done = 0;
    let failure = '';
    try {
      for (const model of list) {
        status.textContent = `Updating ${done + 1} of ${list.length}: ${model.name}`;
        await update({
          gameId: ctx.gameId,
          path: ctx.path,
          packageId: model.installedPackage.id,
          allowNativeInjector: false,
          allowExecutables: [],
          runId: newRunId(),
        });
        done += 1;
      }
      status.textContent = '';
      showToast(`Updated ${done} mods`);
    } catch (error) {
      failure = `${list[done].name}: ${messageFor(error)} Update it from its tile.`;
    } finally {
      running = false;
      await onSettled();
      sync();
    }
    if (failure) {
      status.textContent = failure;
      status.classList.add('modn-status--error');
    }
  });

  sync();
  return { element: button, sync };
}
