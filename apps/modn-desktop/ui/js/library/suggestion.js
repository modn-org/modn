import { declineCollection, installCollection } from '../api.js';
import { messageFor } from '../messages.js';
import { createOperationButton, isOperationActive } from '../op-button.js';
import { showToast } from '../toast.js';
import { element } from './dom.js';

/**
 * The mods of a suggestion that the installation does not hold.
 * @param {{mods?: {id: string, installed?: boolean}[]}} suggestion
 */
export function absentMods(suggestion) {
  return (suggestion.mods ?? []).filter((mod) => mod.installed !== true);
}

/**
 * The install request for the checked mods, or null when none is checked.
 * Checking a native-code mod approves it, because the sheet labels it.
 * @param {{id: string, native_injector?: boolean}[]} mods
 * @param {Set<string>} checked
 * @returns {{skip: string[], native: boolean}|null}
 */
export function chosenRequest(mods, checked) {
  const chosen = mods.filter((mod) => checked.has(mod.id));
  if (chosen.length === 0) {
    return null;
  }
  return {
    skip: mods.filter((mod) => !checked.has(mod.id)).map((mod) => mod.id),
    native: chosen.some((mod) => mod.native_injector === true),
  };
}

/**
 * The first-install suggestion sheet: a `main` collection with each absent
 * mod preselected. Install installs the checked mods as one stack; Not now
 * remembers the answer. dismiss closes an answered sheet after a settling
 * install shows its result; destroy closes it at once.
 * @param {Object} suggestion
 * @param {{gameId: string, path: string}} ctx
 * @param {{hooks: Object, launchUndo: Function,
 *   onAnswered: () => Promise<void>}} options
 * @returns {{element: HTMLElement, dismiss: () => void, destroy: () => void}}
 */
export function createSuggestionSheet(suggestion, ctx, options) {
  const mods = absentMods(suggestion);
  const checked = new Set(mods.map((mod) => mod.id));
  let destroyed = false;
  let installState = 'idle';
  let destroyWhenSettled = false;
  const sheet = element('section', 'modn-card modn-suggestion');
  sheet.dataset.testid = 'collection-suggestion';
  sheet.setAttribute('aria-label', `Suggested collection: ${suggestion.name}`);
  sheet.append(element('h2', undefined, `Start with ${suggestion.name}`));
  sheet.append(element('p', 'modn-muted', suggestion.summary));
  const list = element('ul', 'modn-suggestion__list');
  const boxes = [];
  for (const mod of mods) {
    const item = element('li', 'modn-suggestion__item');
    const label = element('label');
    const box = document.createElement('input');
    box.type = 'checkbox';
    box.checked = true;
    box.dataset.testid = `suggestion-mod-${mod.id}`;
    box.addEventListener('change', () => {
      if (box.checked) {
        checked.add(mod.id);
      } else {
        checked.delete(mod.id);
      }
      install.setExternalDisabled(checked.size === 0);
    });
    boxes.push(box);
    label.append(box, element('span', undefined, ` ${mod.name ?? mod.id} ${mod.version ?? ''}`));
    item.append(label);
    if (mod.native_injector === true) {
      item.append(element('span', 'modn-tag modn-tile__warning', 'Native code'));
    }
    list.append(item);
  }
  const install = createOperationButton({
    ...options.hooks,
    launchUndo: options.launchUndo,
    label: 'Install selected',
    action: 'Install',
    testId: 'suggestion-install',
    ariaLabel: `Install the selected mods of ${suggestion.name}`,
    ask: true,
    prepare: async () => chosenRequest(mods, checked),
    onStateChange: (name) => {
      installState = name;
      const active = isOperationActive(name);
      for (const box of boxes) {
        box.disabled = active;
      }
      if (destroyWhenSettled && !active) {
        destroyWhenSettled = false;
        install.destroy();
      }
    },
    run: ({ runId, params, approvals }) =>
      installCollection({
        gameId: ctx.gameId,
        path: ctx.path,
        bucket: suggestion.bucket,
        collection: suggestion.id,
        skip: params.skip,
        allowNativeInjector: params.native || approvals.native,
        allowExecutables: approvals.executables,
        runId,
      }),
    onSettled: options.onAnswered,
  });
  const decline = element('button', 'modn-button modn-button--quiet', 'Not now');
  decline.type = 'button';
  decline.dataset.testid = 'suggestion-decline';
  decline.addEventListener('click', async () => {
    decline.disabled = true;
    try {
      await declineCollection({
        gameId: ctx.gameId,
        bucket: suggestion.bucket,
        collection: suggestion.id,
      });
      if (destroyed) {
        return;
      }
      await options.onAnswered();
    } catch (error) {
      decline.disabled = false;
      showToast(messageFor(error));
    }
  });
  const actions = element('div', 'modn-actions');
  actions.append(install.element, decline);
  sheet.append(list, actions);

  function destroy() {
    if (destroyed) {
      return;
    }
    destroyed = true;
    install.destroy();
    sheet.remove();
  }

  function dismiss() {
    if (destroyed) {
      return;
    }
    destroyed = true;
    sheet.remove();
    if (installState === 'settling') {
      destroyWhenSettled = true;
      return;
    }
    install.destroy();
  }

  return { element: sheet, destroy, dismiss };
}
