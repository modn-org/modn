import { installMod, uninstall, update } from '../api.js';
import { messageFor } from '../messages.js';

/**
 * The one main action of a mod: Install, Update or Uninstall. A pinned mod
 * offers no update, because Modn skips it.
 * @param {ReturnType<typeof import('./model.js').modelOf>} model
 * @param {{gameId: string, modId: string, path: string, nxm?: string}} ctx
 * @returns {{label: string, action: string, ariaLabel: string,
 *   run: Function, blocked?: string}}
 */
export function actionFor(model, ctx) {
  const choice = (label, run, blocked) => ({
    label,
    action: label,
    ariaLabel: `${label} ${model.name}`,
    run,
    blocked,
  });
  const { installed } = model;
  if (!ctx.path || (!installed && !model.entry)) {
    const reason = ctx.path ? messageFor('MOD_NOT_FOUND') : 'Choose an installation first.';
    return choice('Install', () => Promise.resolve(), reason);
  }
  if (!installed) {
    return choice('Install', ({ runId, approvals }) =>
      installMod({
        gameId: ctx.gameId,
        path: ctx.path,
        modId: ctx.modId,
        allowNativeInjector: approvals.native,
        allowExecutables: approvals.executables,
        nxm: ctx.nxm || null,
        runId,
      }),
    );
  }
  if (model.hasUpdate && installed.pinned !== true) {
    return choice('Update', ({ runId, approvals }) =>
      update({
        gameId: ctx.gameId,
        path: ctx.path,
        packageId: installed.id,
        allowNativeInjector: approvals.native,
        allowExecutables: approvals.executables,
        runId,
      }),
    );
  }
  return choice('Uninstall', ({ runId }) =>
    uninstall({ gameId: ctx.gameId, path: ctx.path, packageId: installed.id, runId }),
  );
}
