import { dismissNxm, installNxmDirect, newRunId, planNxmDirect } from '../api.js';
import { openDirectReview } from '../details/plan.js';
import { messageFor } from '../messages.js';
import { failureCode } from '../nxm.js';
import { showToast } from '../toast.js';
import { createFomodSheet } from './fomod.js';

async function dismissQuietly(handle) {
  try {
    await dismissNxm({ handle });
  } catch {
    return;
  }
}

/**
 * Opens the direct-install flow of one held Nexus link on the current
 * installation: the protected review, or the FOMOD wizard when the
 * downloaded archive has an installer. Committing or dismissing forgets
 * the handle in Rust.
 * @param {string} handle
 * @param {{ctx: {gameId: string, path: string}, host: HTMLElement, hooks: Object,
 *   launchUndo: Function|null, onSettled: () => void|Promise<void>,
 *   onError: (message: string) => void, signal?: AbortSignal|null}} deps
 */
export async function openNxmDirect(handle, deps) {
  const { ctx } = deps;
  let report;
  try {
    report = await planNxmDirect({ handle, gameId: ctx.gameId, path: ctx.path });
  } catch (error) {
    deps.onError(messageFor(failureCode(error)));
    await dismissQuietly(handle);
    return;
  }
  if (deps.signal?.aborted) {
    await dismissQuietly(handle);
    return;
  }
  if (report && report.fomod && Array.isArray(report.fomod.steps)) {
    const label =
      report.mod_id && report.file_id
        ? `Nexus Mods mod ${report.mod_id} file ${report.file_id}`
        : 'Nexus Mods download';
    deps.host.replaceChildren(
      createFomodSheet(report.fomod, label, ctx, {
        hooks: deps.hooks,
        launchUndo: deps.launchUndo,
        install: ({ runId, selections }) =>
          installNxmDirect({ gameId: ctx.gameId, path: ctx.path, nxm: handle, selections, runId }),
        onDone: async () => {
          deps.host.replaceChildren();
          await dismissQuietly(handle);
          await deps.onSettled();
        },
        onError: deps.onError,
      }),
    );
    return;
  }
  openDirectReview({
    plan: report,
    onInstall: (granted) =>
      installNxmDirect({
        gameId: ctx.gameId,
        path: ctx.path,
        nxm: handle,
        allowNativeInjector: granted.native,
        allowExecutables: granted.executables,
        runId: newRunId(),
      }),
    onDismiss: () => {
      void dismissQuietly(handle);
    },
    onDone: async () => {
      showToast('Install done');
      await deps.onSettled();
    },
  });
}
