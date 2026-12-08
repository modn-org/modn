import { catalog, copyDiagnostics, installMod, openLogFolder, listPackages, planInstall, uninstall, update } from './api.js';
import { messageFor } from './messages.js';
import { createOperationButton } from './op-button.js';
import { showToast } from './toast.js';
import { canAdopt, createAdoptButton } from './details/adopt.js';
import { element } from './details/dom.js';
import { createHistorySection, undoHooks } from './details/history.js';
import {
  bucketOf,
  describeMod,
  modelOf,
  stateLabel,
  versionOf,
} from './details/model.js';
import { createMediaSection, creditsOf } from './details/media.js';
import { createPlanSection } from './details/plan.js';

function libraryHref(ctx) {
  const path = ctx.path ? `?path=${encodeURIComponent(ctx.path)}` : '';
  return `#/game/${encodeURIComponent(ctx.gameId)}${path}`;
}

function noRun() {
  return Promise.resolve();
}

function actionFor(model, ctx) {
  const name = model.entry && typeof model.entry.name === 'string' ? model.entry.name : ctx.modId;
  if (!ctx.path) {
    return {
      label: 'Install',
      action: 'Install',
      ariaLabel: `Install ${name}`,
      run: noRun,
      blocked: 'Choose an installation first.',
    };
  }
  if (!model.installed) {
    if (!model.entry) {
      return {
        label: 'Install',
        action: 'Install',
        ariaLabel: `Install ${name}`,
        run: noRun,
        blocked: messageFor('MOD_NOT_FOUND'),
      };
    }
    return {
      label: 'Install',
      action: 'Install',
      ariaLabel: `Install ${name}`,
      run: ({ runId, approvals }) =>
        installMod({
          gameId: ctx.gameId,
          path: ctx.path,
          modId: ctx.modId,
          allowNativeInjector: approvals.native,
          allowExecutables: approvals.executables,
          nxm: ctx.nxm || null,
          runId,
        }),
    };
  }
  const installed = model.installed;
  if (model.hasUpdate) {
    return {
      label: 'Update',
      action: 'Update',
      ariaLabel: `Update ${name}`,
      run: ({ runId, approvals }) =>
        update({
          gameId: ctx.gameId,
          path: ctx.path,
          packageId: installed.id,
          allowNativeInjector: approvals.native,
          allowExecutables: approvals.executables,
          runId,
        }),
    };
  }
  return {
    label: 'Uninstall',
    action: 'Uninstall',
    ariaLabel: `Uninstall ${name}`,
    run: ({ runId }) =>
      uninstall({
        gameId: ctx.gameId,
        path: ctx.path,
        packageId: installed.id,
        runId,
      }),
  };
}

/**
 * Mod details view: one mod, its one-click operation, a collapsed file plan,
 * its operation history with Undo, Copy diagnostics and Open log folder.
 * @param {HTMLElement} root
 * @param {{gameId: string, modId: string, path: string}} ctx
 * @param {AbortSignal} [signal]
 */
export async function render(root, ctx, signal) {
  if (signal?.aborted) {
    return;
  }
  const view = element('div', 'modn-view modn-details');
  view.dataset.testid = 'mod-details';
  view.dataset.gameId = ctx.gameId;
  view.dataset.modId = ctx.modId;

  const back = element('a', 'modn-link modn-details__back', '← Library');
  back.href = libraryHref(ctx);
  back.dataset.testid = 'details-back';
  back.setAttribute('aria-label', `Back to the ${ctx.gameId} library`);

  const header = element('header', 'modn-view__header modn-details__header');
  const titles = element('div', 'modn-row__text modn-details__titles');
  const title = element('h1', 'modn-details__title', ctx.modId);
  const meta = element('p', 'modn-muted modn-details__meta');
  meta.dataset.testid = 'details-meta';
  const description = element('p', 'modn-details__description', 'Loading mod…');
  description.dataset.testid = 'details-description';
  const state = element('p', 'modn-details__state');
  state.dataset.testid = 'details-state';
  const credits = element('p', 'modn-muted modn-details__credits');
  credits.dataset.testid = 'details-credits';
  titles.append(title, meta, description, credits, state);
  const actions = element('div', 'modn-actions modn-details__actions');
  header.append(titles, actions);

  const status = element('p', 'modn-status');
  status.dataset.testid = 'details-status';
  status.setAttribute('role', 'status');

  const media = createMediaSection(ctx);
  const plan = createPlanSection(ctx);
  const historySection = createHistorySection(ctx, { reload });
  const footer = element('footer', 'modn-details__footer');
  const copy = element('button', 'modn-button modn-button--secondary', 'Copy diagnostics');
  copy.type = 'button';
  copy.dataset.testid = 'copy-diagnostics';
  copy.setAttribute('aria-label', 'Copy diagnostics');
  copy.addEventListener('click', () => {
    void copyReport(copy);
  });
  const openLog = element('button', 'modn-button modn-button--secondary', 'Open log folder');
  openLog.type = 'button';
  openLog.dataset.testid = 'open-log-folder';
  openLog.setAttribute('aria-label', 'Open log folder');
  openLog.addEventListener('click', () => {
    void openLogFolder().catch((error) => showToast(messageFor(error)));
  });
  footer.append(copy, openLog);

  view.append(
    back,
    header,
    status,
    media.element,
    plan,
    historySection.element,
    footer,
  );
  root.append(view);

  let operation = null;
  let adoption = null;

  function releaseView() {
    if (operation) {
      operation.destroy();
      operation = null;
    }
    if (adoption) {
      adoption.destroy();
      adoption = null;
    }
  }
  if (signal) {
    if (signal.aborted) {
      releaseView();
    } else {
      signal.addEventListener('abort', releaseView, { once: true });
    }
  }

  async function copyReport(button) {
    button.disabled = true;
    try {
      await copyDiagnostics();
      showToast('Diagnostics copied.');
    } catch (error) {
      showToast(messageFor(error));
    } finally {
      button.disabled = false;
    }
  }

  function showError(message) {
    status.textContent = message;
    status.classList.add('modn-status--error');
  }

  async function reload() {
    if (signal?.aborted) {
      return;
    }
    root.replaceChildren();
    await render(root, ctx, signal);
  }

  function renderAction(model) {
    if (signal?.aborted) {
      return;
    }
    if (operation) {
      operation.destroy();
      operation = null;
    }
    const choice = actionFor(model, ctx);
    operation = createOperationButton({
      ...undoHooks(ctx.gameId),
      ask: true,
      label: choice.label,
      action: choice.action,
      ariaLabel: choice.ariaLabel,
      plan: () =>
        planInstall({
          gameId: ctx.gameId,
          path: ctx.path,
          modId: ctx.modId,
        }),
      run: choice.run,
      onSettled: reload,
      onError: showError,
    });
    if (choice.blocked) {
      operation.setBlocked(choice.blocked);
    }
    actions.replaceChildren(operation.element);
    if (adoption) {
      adoption.destroy();
      adoption = null;
    }
    if (canAdopt(model)) {
      adoption = createAdoptButton(ctx, { onSettled: reload, onError: showError });
      actions.append(adoption.element);
    }
  }

  async function apply() {
    if (signal?.aborted) {
      return;
    }
    status.classList.remove('modn-status--error');
    status.textContent = 'Loading mod…';
    let model = { entry: null, installed: null, hasUpdate: false };
    if (!ctx.path) {
      meta.textContent = ctx.gameId;
      description.textContent = 'Choose an installation first.';
      state.textContent = 'No installation selected';
      renderAction(model);
      status.textContent = '';
    } else {
      try {
        const [entries, packages] = await Promise.all([
          catalog({ gameId: ctx.gameId, path: ctx.path, query: ctx.modId }),
          listPackages({ gameId: ctx.gameId, path: ctx.path }),
        ]);
        if (signal?.aborted) {
          return;
        }
        model = modelOf(ctx.modId, entries, packages);
        title.textContent =
          model.entry && typeof model.entry.name === 'string' ? model.entry.name : ctx.modId;
        meta.textContent = [versionOf(model), bucketOf(model)].filter(Boolean).join(' · ');
        description.textContent = describeMod(model.entry);
        credits.textContent = creditsOf(model.entry);
        media.show(model.entry);
        state.textContent = stateLabel(model);
        renderAction(model);
        status.textContent = '';
      } catch (error) {
        if (signal?.aborted) {
          return;
        }
        const message = messageFor(error);
        showError(message);
        description.textContent = 'Mod details are unavailable.';
        state.textContent = '';
        renderAction(model);
        if (operation) {
          operation.setBlocked(message);
        }
      }
    }
    if (signal?.aborted) {
      return;
    }
    await historySection.load(model);
  }

  await apply();
}
