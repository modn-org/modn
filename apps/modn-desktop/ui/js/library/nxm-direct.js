import {
  dismissNxm,
  installNxmDirect,
  onProgress,
  planNxmDirect,
} from '../api.js';
import { openDirectReview } from '../details/plan.js';
import { messageFor } from '../messages.js';
import { failureCode } from '../nxm.js';
import { displayPath } from '../path.js';
import { showToast } from '../toast.js';
import { createFomodSheet } from './fomod.js';

async function dismissQuietly(handle) {
  try {
    await dismissNxm({ handle });
  } catch {
    return;
  }
}

function operationIdOf(result) {
  if (!result || typeof result !== 'object') {
    return null;
  }
  if (typeof result.operationId === 'string') {
    return result.operationId;
  }
  return typeof result.operation_id === 'string' ? result.operation_id : null;
}

/**
 * Opens the direct-install flow of one held Nexus link on the current
 * installation: the protected review, or the FOMOD wizard when the
 * downloaded archive has an installer. Committing or dismissing forgets
 * the handle in Rust. When the view goes away, any open review closes
 * and the handle is dismissed, so a stale review cannot write to the
 * previous game.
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

  let removeAbort = () => {};
  const onAbort = () => {
    closeReview();
    void dismissQuietly(handle);
  };
  if (deps.signal && typeof deps.signal.addEventListener === 'function') {
    deps.signal.addEventListener('abort', onAbort, { once: true });
    removeAbort = () => {
      if (typeof deps.signal.removeEventListener === 'function') {
        deps.signal.removeEventListener('abort', onAbort);
      }
    };
  }

  let review = null;
  function closeReview() {
    const current = review;
    review = null;
    if (current) {
      current.close();
    }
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
          removeAbort();
          deps.host.replaceChildren();
          await dismissQuietly(handle);
          await deps.onSettled();
        },
        onError: deps.onError,
      }),
    );
    return;
  }
  review = openDirectReview({
    plan: report,
    target: displayPath(ctx.path),
    onInstall: async (granted, { runId, progress, cancelled }) => {
      let off = null;
      try {
        off = await onProgress(runId, (event) => {
          const phase = event && typeof event.phase === 'string' ? event.phase : '';
          progress(phase ? `Installing… ${phase}` : 'Installing…');
        });
      } catch {
        off = null;
      }
      if (cancelled()) {
        if (off) {
          off();
        }
        throw { code: 'CANCELLED' };
      }
      try {
        return await installNxmDirect({
          gameId: ctx.gameId,
          path: ctx.path,
          nxm: handle,
          allowNativeInjector: granted.native,
          allowExecutables: granted.executables,
          runId,
        });
      } finally {
        if (off) {
          off();
        }
      }
    },
    onStale: async () => {
      removeAbort();
      await openNxmDirect(handle, deps);
    },
    onDismiss: () => {
      removeAbort();
      void dismissQuietly(handle);
    },
    onDone: async (result) => {
      removeAbort();
      const operationId = operationIdOf(result);
      if (operationId && deps.launchUndo) {
        showToast('Install done', {
          actionLabel: 'Undo',
          onAction: () => deps.launchUndo(operationId),
        });
      } else {
        showToast('Install done');
      }
      await deps.onSettled();
    },
  });
}
