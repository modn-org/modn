import { catalog, copyDiagnostics, listPackages, openLogFolder, planInstall } from './api.js';
import { createMenu } from './menu.js';
import { messageFor } from './messages.js';
import { createOperationButton } from './op-button.js';
import { showToast } from './toast.js';
import { actionFor } from './details/action.js';
import { createActivity } from './details/activity.js';
import { canAdopt, createAdoptButton } from './details/adopt.js';
import { element } from './details/dom.js';
import { createFacts } from './details/facts.js';
import { createFiles } from './details/files.js';
import { createHistorySection } from './details/history.js';
import { createMediaSection } from './details/media.js';
import { describeMod, modelOf, stateLabel } from './details/model.js';
import { createRelated } from './details/related.js';
import { createRequirements } from './details/requirements.js';
import { createTabs } from './details/tabs.js';
import { createEnableButton } from './library/enable.js';
import { lastPageHref } from './library/pages.js';
import { createPinButton } from './library/pin.js';

/**
 * The page of one mod: its pictures, an install bar with the one main action,
 * a facts sidebar, and tabs for the description, the required mods, the files
 * and the operation history with Undo.
 * @param {HTMLElement} root
 * @param {{gameId: string, modId: string, path: string}} ctx
 * @param {AbortSignal} [signal]
 */
export async function render(root, ctx, signal) {
  if (signal?.aborted) {
    return;
  }
  const media = createMediaSection(ctx);
  signal?.addEventListener('abort', media.destroy, { once: true });
  const activity = createActivity(ctx);
  signal?.addEventListener('abort', activity.leave, { once: true });
  await renderPage(root, ctx, signal, { media, activity, tab: 'description' });
}

async function renderPage(root, ctx, signal, kept) {
  const { media, activity } = kept;
  const view = element('div', 'modn-view modn-details');
  view.dataset.testid = 'mod-details';
  view.dataset.gameId = ctx.gameId;
  view.dataset.modId = ctx.modId;

  const back = element('a', 'modn-link modn-details__back', '← Library');
  back.href = lastPageHref(ctx);
  back.dataset.testid = 'details-back';
  back.setAttribute('aria-label', `Back to the ${ctx.gameId} library`);

  const header = element('header', 'modn-view__header modn-details__header');
  const titles = element('div', 'modn-row__text modn-details__titles');
  const title = element('h1', 'modn-details__title', ctx.modId);
  const summary = element('p', 'modn-muted modn-details__summary');
  summary.dataset.testid = 'details-summary';
  summary.hidden = true;
  const status = element('p', 'modn-status');
  status.dataset.testid = 'details-status';
  status.setAttribute('role', 'status');
  titles.append(title, summary, status);
  header.append(titles);

  const bar = element('section', 'modn-card modn-details__bar');
  bar.setAttribute('aria-label', 'Manage this mod');
  const state = element('p', 'modn-details__state');
  state.dataset.testid = 'details-state';
  const actions = element('div', 'modn-actions modn-details__actions');

  const about = element('div', 'modn-details__panel modn-details__about');
  const description = element('p', 'modn-details__description', 'Loading mod…');
  description.dataset.testid = 'details-description';
  about.append(description);

  const facts = createFacts(ctx);
  const related = createRelated(ctx);
  const side = element('div', 'modn-details__side');
  side.append(facts.element, ...related.elements);
  const toggles = {};
  activity.show({
    reload,
    onChange(busy, isOwn) {
      for (const toggle of Object.values(toggles)) {
        toggle.disabled = busy;
      }
      if (!busy && isOwn) {
        files.forget();
        showTab();
      }
    },
  });
  const requirements = createRequirements(ctx);
  const files = createFiles(ctx);
  const historySection = createHistorySection(ctx, activity);
  const tabs = createTabs({
    label: 'Mod information',
    selected: kept.tab,
    tabs: [
      { id: 'description', label: 'Description', panel: about },
      { id: 'requirements', label: 'Requirements', panel: requirements.element },
      { id: 'files', label: 'Files', panel: files.element },
      { id: 'history', label: 'History', panel: historySection.element },
    ],
    onSelect(id) {
      kept.tab = id;
      showTab();
    },
  });
  const footer = element('div', 'modn-details__footer');
  const more = element('button', 'modn-button modn-button--quiet', '⋯');
  more.type = 'button';
  more.dataset.testid = 'details-more';
  more.setAttribute('aria-label', 'More actions');
  footer.append(more);
  const menu = createMenu({
    anchor: more,
    container: footer,
    id: 'modn-details-menu',
    label: 'More actions',
    testId: 'details-menu',
    listItems: () => [
      { label: 'Copy diagnostics', testId: 'copy-diagnostics', onPick: copyReport },
      { label: 'Open log folder', testId: 'open-log-folder', onPick: openLog },
    ],
  });
  bar.append(state, actions, activity.element, footer);

  const layout = element('div', 'modn-details__layout');
  const main = element('div', 'modn-details__main');
  main.append(media.element, bar, tabs.element);
  layout.append(main, side);
  view.append(back, header, layout);
  root.append(view);

  let shown = null;
  let operation = null;
  let adoption = null;

  function releaseView() {
    menu.close();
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

  async function copyReport() {
    try {
      await copyDiagnostics(ctx);
      showToast('Diagnostics copied.');
    } catch (error) {
      showToast(messageFor(error));
    }
  }

  function openLog() {
    openLogFolder().catch((error) => showToast(messageFor(error)));
  }

  function showTab() {
    if (signal?.aborted) {
      return;
    }
    if (shown && kept.tab === 'files') {
      void files.show(shown);
    } else if (shown && kept.tab === 'history') {
      void historySection.load(shown);
    }
  }

  function showError(message) {
    status.textContent = message;
    status.classList.add('modn-status--error');
  }

  async function reload() {
    if (signal?.aborted) {
      return null;
    }
    menu.close();
    root.replaceChildren();
    return renderPage(root, ctx, signal, kept);
  }

  async function onToggled(name, { hadFocus }) {
    const page = await activity.settled();
    if (hadFocus && document.activeElement === document.body) {
      page?.focusToggle(name);
    }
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
      ...activity.follow(),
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
      adoption = createAdoptButton(ctx, { ...activity.follow(), onError: showError });
      actions.append(adoption.element);
    }
    if (model.installed) {
      const { isBusy } = activity;
      toggles.enable = createEnableButton(model.installed, model.name, ctx, {
        onChanged: (change) => onToggled('enable', change),
        isBusy,
      });
      toggles.pin = createPinButton(
        model.installed,
        model.name,
        ctx,
        (change) => onToggled('pin', change),
        null,
        isBusy,
      );
      for (const toggle of Object.values(toggles)) {
        toggle.disabled = isBusy();
        actions.append(toggle);
      }
    }
  }

  async function apply() {
    if (signal?.aborted) {
      return;
    }
    status.classList.remove('modn-status--error');
    status.textContent = 'Loading mod…';
    let model = modelOf(ctx.modId, [], []);
    requirements.show(model, [], []);
    if (!ctx.path) {
      description.textContent = 'Choose an installation first.';
      state.textContent = 'No installation selected';
      renderAction(model);
      status.textContent = '';
    } else {
      try {
        const [entries, packages] = await Promise.all([
          catalog({ gameId: ctx.gameId, path: ctx.path }),
          listPackages({ gameId: ctx.gameId, path: ctx.path }),
        ]);
        if (signal?.aborted) {
          return;
        }
        model = modelOf(ctx.modId, entries, packages);
        title.textContent = model.name;
        summary.textContent = model.entry?.summary || '';
        summary.hidden = summary.textContent === '';
        description.textContent = describeMod(model.entry);
        facts.show(model);
        void related.show(model, entries, packages);
        const needed = requirements.show(model, entries, packages);
        tabs.rename('requirements', needed > 0 ? `Requirements (${needed})` : 'Requirements');
        void media.show(model.entry, model.name);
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
    shown = model;
    showTab();
  }

  await apply();
  return { focusToggle: (name) => toggles[name]?.focus() };
}
