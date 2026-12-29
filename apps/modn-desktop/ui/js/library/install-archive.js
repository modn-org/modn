import { fomodInstaller, installArchive, pickArchive } from '../api.js';
import { createOperationButton } from '../op-button.js';

export function createInstallArchive({
  ctx,
  hooks,
  launchUndo,
  onFomod,
  onSettled,
  onError,
  onBlocked,
}) {
  return createOperationButton({
    ...hooks,
    launchUndo,
    label: 'Install archive',
    action: 'Install',
    testId: 'library-install-archive',
    ariaLabel: `Install a local archive in ${ctx.gameId}`,
    disabled: !ctx.path,
    ask: true,
    prepare: async () => {
      const archive = await pickArchive();
      if (!archive) {
        return null;
      }
      const schema = await fomodInstaller({ archive });
      if (Array.isArray(schema?.steps)) {
        onFomod(schema, archive);
        return null;
      }
      return { archive };
    },
    run: ({ runId, params, approvals }) =>
      installArchive({
        gameId: ctx.gameId,
        path: ctx.path,
        archive: params.archive,
        allowNativeInjector: approvals.native,
        allowExecutables: approvals.executables,
        runId,
      }),
    onSettled,
    onError,
    onBlocked,
  });
}
