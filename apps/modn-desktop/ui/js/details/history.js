import { history, undo } from '../api.js';
import { hasUndo } from '../library/undo-target.js';
import { messageFor } from '../messages.js';
import { createOperationButton } from '../op-button.js';
import { element } from './dom.js';
import { formatWhen, historyForMod, undoLabel } from './model.js';

/**
 * Undo plumbing shared with the operation buttons: the undo command itself.
 * @param {string} gameId
 * @returns {{runUndo: Function}}
 */
export function undoHooks(gameId) {
  return {
    runUndo: ({ runId, operationId, approvals }) =>
      undo({
        operationId,
        runId,
        allowNativeInjector: approvals.native,
        allowExecutables: approvals.executables,
      }),
  };
}

/**
 * Operation history of one mod, newest first, each row with Undo. `load` reads
 * it once, so a second visit does not replace a row while its Undo runs.
 * @param {{gameId: string, modId: string, path: string}} ctx
 * @param {ReturnType<typeof import('./activity.js').createActivity>} activity
 * @returns {{element: HTMLElement, load: (model: Object) => Promise<void>}}
 */
export function createHistorySection(ctx, activity) {
  const section = element('div', 'modn-details__panel modn-details__history');
  section.dataset.testid = 'details-history';
  const status = element('p', 'modn-status');
  status.setAttribute('role', 'status');
  const list = element('ul', 'modn-history');
  list.setAttribute('aria-label', 'Operation history');
  section.append(status, list);

  let loadStatus = 'idle';

  function showError(message) {
    status.textContent = message;
    status.classList.add('modn-status--error');
  }

  function rowOf(entry) {
    const row = element('li', 'modn-row modn-history__entry');
    row.dataset.operationId = typeof entry.id === 'string' ? entry.id : '';
    const text = element('div', 'modn-row__text');
    const label = undoLabel(entry);
    text.append(element('p', 'modn-history__label', label));
    const when = formatWhen(entry.recorded_at);
    if (when) {
      text.append(element('p', 'modn-muted', when));
    }
    row.append(text);
    if (!hasUndo(entry)) {
      return row;
    }
    const action = createOperationButton({
      ...activity.follow(() => action.destroy()),
      label: 'Undo',
      action: 'Undo',
      testId: 'history-undo',
      ariaLabel: `Undo ${label}`,
      ask: true,
      run: ({ runId, approvals }) =>
        undo({
          operationId: entry.id,
          runId,
          allowNativeInjector: approvals.native,
          allowExecutables: approvals.executables,
        }),
      onError: showError,
    });
    row.append(action.element);
    return row;
  }

  function renderEntries(entries) {
    list.replaceChildren();
    if (entries.length === 0) {
      const empty = element('li', 'modn-muted', 'No operations for this mod yet.');
      empty.dataset.testid = 'details-history-empty';
      list.append(empty);
      return;
    }
    for (const entry of entries) {
      list.append(rowOf(entry));
    }
  }

  async function load(model) {
    if (loadStatus !== 'idle') {
      return;
    }
    loadStatus = 'loading';
    status.classList.remove('modn-status--error');
    status.textContent = 'Loading history…';
    try {
      const entries = await history({ gameId: ctx.gameId, path: ctx.path });
      const packageId =
        model && model.installed && typeof model.installed.id === 'string'
          ? model.installed.id
          : '';
      renderEntries(historyForMod(entries, ctx.modId, packageId));
      status.textContent = '';
      loadStatus = 'loaded';
    } catch (error) {
      showError(messageFor(error));
      loadStatus = 'idle';
    }
  }

  return { element: section, load };
}
