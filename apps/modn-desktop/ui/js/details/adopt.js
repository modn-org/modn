import { adoptCatalog } from '../api.js';
import { createOperationButton } from '../op-button.js';
import { undoHooks } from './history.js';

/**
 * Whether the mod is in the catalog and Modn does not manage it, so its
 * files may already be in the game from a manual install.
 * @param {{entry: Object|null, installed: Object|null}} model
 */
export function canAdopt(model) {
  return Boolean(model.entry) && !model.installed;
}

/**
 * Adopt existing files: one click records ownership of a manual install
 * from the verified catalog release. Modn checks every file's size and
 * BLAKE3 digest first and never changes game files.
 * @param {{gameId: string, path: string, modId: string}} ctx
 * @param {{onSettled: () => void|Promise<void>, onStateChange: (name: string) => void,
 *   onError: (message: string) => void}} options
 */
export function createAdoptButton(ctx, { onSettled, onStateChange, onError }) {
  const adoption = createOperationButton({
    ...undoHooks(ctx.gameId),
    label: 'Adopt existing files',
    action: 'Adopt',
    testId: 'details-adopt',
    ariaLabel: `Adopt the files of ${ctx.modId} that are already in the game`,
    disabled: !ctx.path,
    run: ({ runId }) =>
      adoptCatalog({ gameId: ctx.gameId, path: ctx.path, modId: ctx.modId, runId }),
    onSettled,
    onStateChange,
    onError,
  });
  adoption.button.classList.add('modn-button--secondary');
  return adoption;
}
