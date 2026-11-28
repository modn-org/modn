import { importPack, pickPack } from '../api.js';
import { createOperationButton } from '../op-button.js';
import { createUndoLauncher, undoHooks } from './tile.js';

/**
 * Import pack: one file choice and one click install the packages of a pack
 * lockfile as one stack, with the approval ask, progress and undo of the
 * other operations.
 * @param {{
 *   ctx: {gameId: string, path: string},
 *   askHost: HTMLElement,
 *   undoHost: HTMLElement,
 *   status: HTMLElement,
 *   onSettled: () => void|Promise<void>,
 *   onBlocked: (reason: string, code: string) => void,
 * }} options
 */
export function createPackImport({ ctx, askHost, undoHost, status, onSettled, onBlocked }) {
  const hooks = undoHooks(ctx.gameId);
  return createOperationButton({
    ...hooks,
    launchUndo: createUndoLauncher({ ...hooks, host: undoHost, onSettled }),
    label: 'Import pack',
    action: 'Import',
    testId: 'library-import-pack',
    ariaLabel: `Import a pack lockfile into ${ctx.gameId}`,
    disabled: !ctx.path,
    askHost,
    prepare: async () => {
      const pack = await pickPack();
      return pack ? { pack } : null;
    },
    run: ({ runId, params, approvals }) =>
      importPack({
        gameId: ctx.gameId,
        path: ctx.path,
        pack: params.pack,
        allowNativeInjector: approvals.native,
        allowExecutables: approvals.executables,
        runId,
      }),
    onSettled,
    onError(message) {
      status.textContent = message;
      status.classList.add('modn-status--error');
    },
    onBlocked,
  });
}
