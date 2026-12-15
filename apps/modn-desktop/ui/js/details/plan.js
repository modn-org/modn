import { cancelRun, newRunId, planInstall } from '../api.js';
import { approvalsFrom } from '../library/approvals.js';
import { renderAsk } from '../library/ask.js';
import { messageFor } from '../messages.js';
import { closePrompt, openPrompt } from '../prompt.js';
import { element } from './dom.js';

const BLOCKED_TEXT = 'Modn blocked this plan.';
const EMPTY_TEXT = 'This plan writes no files.';

function planOf(report) {
  if (!report || typeof report !== 'object') {
    return null;
  }
  const plan = report.plan;
  return plan && typeof plan === 'object' ? plan : report;
}

function operationsOf(plan) {
  return plan && Array.isArray(plan.operations) ? plan.operations : [];
}

function blockersOf(report, plan) {
  const blockers = [];
  if (plan && Array.isArray(plan.blockers)) {
    blockers.push(...plan.blockers);
  }
  if (report && typeof report === 'object' && Array.isArray(report.blockers)) {
    blockers.push(...report.blockers);
  }
  return blockers.filter((blocker) => blocker && typeof blocker === 'object');
}

function approvalNeeds(report) {
  if (!report || typeof report !== 'object') {
    return [];
  }
  const approval = report.approval;
  if (!approval || typeof approval !== 'object') {
    return [];
  }
  const uncovered =
    approval.uncovered && typeof approval.uncovered === 'object' ? approval.uncovered : {};
  const needs = [];
  if (uncovered.native_injector === true) {
    needs.push('native code');
  }
  const executables = Array.isArray(uncovered.executables) ? uncovered.executables.length : 0;
  if (executables > 0) {
    needs.push(executables === 1 ? '1 executable' : `${executables} executables`);
  }
  if (needs.length === 0 && approval.required === true) {
    needs.push('this mod');
  }
  return needs;
}

function operationRow(operation) {
  const removing = operation.kind === 'remove' || operation.remove === true;
  const row = element('li', 'modn-review__row');
  row.dataset.operation = removing ? 'remove' : 'write';
  const path = element(
    'span',
    'modn-review__path',
    typeof operation.destination === 'string' ? operation.destination : '',
  );
  row.append(path, element('span', 'modn-review__tag', removing ? 'Remove' : 'Write'));
  return row;
}

/**
 * Renders one plan's operations, blockers and approval note into the given
 * review elements. Shared by the Details plan and the direct Nexus review.
 * @param {Object|null} plan
 * @param {Object[]} blockers
 * @param {string[]} needs
 * @param {HTMLElement} status
 * @param {HTMLElement} list
 * @param {HTMLElement} note
 */
export function renderPlan(plan, blockers, needs, status, list, note) {
  const operations = operationsOf(plan);
  list.replaceChildren();
  if (operations.length === 0) {
    const empty = element('li', 'modn-review__muted', EMPTY_TEXT);
    empty.dataset.testid = 'details-plan-empty';
    list.append(empty);
  }
  for (const operation of operations) {
    if (operation && typeof operation === 'object') {
      list.append(operationRow(operation));
    }
  }
  for (const blocker of blockers) {
    const reason = element('li', 'modn-review__blocker', messageFor(blocker.code));
    reason.dataset.code = typeof blocker.code === 'string' ? blocker.code : '';
    list.append(reason);
  }
  note.textContent =
    needs.length > 0 ? `Approval needed: ${needs.join(', ')}.` : 'No approval needed.';
  status.classList.toggle('modn-review__status--error', blockers.length > 0);
  if (blockers.length > 0) {
    status.textContent = BLOCKED_TEXT;
  } else {
    status.textContent = operations.length === 1 ? '1 file' : `${operations.length} files`;
  }
}

function errorCode(error) {
  if (error && typeof error === 'object' && typeof error.code === 'string') {
    return error.code;
  }
  return typeof error === 'string' ? error : '';
}

function approvalNeedsOf(plan) {
  const blockers = plan && Array.isArray(plan.blockers) ? plan.blockers : [];
  const paths = blockers.filter(
    (blocker) =>
      blocker &&
      blocker.code === 'EXECUTABLE_PAYLOAD' &&
      typeof blocker.executable === 'string' &&
      blocker.executable.length > 0,
  );
  if (paths.length === 0) {
    return [];
  }
  return [paths.length === 1 ? '1 executable' : `${paths.length} executables`];
}

/**
 * The protected review of one direct Nexus install: the plan's files and
 * blockers, with Install and Cancel. Install commits the reviewed plan in
 * Rust; an approval refusal opens the protected approval ask and resends
 * with the granted approvals. Declining keeps the previous approvals.
 * Closing without installing dismisses the handle, so Rust forgets the
 * link. A stale plan (`PLAN_STALE`) hands back through `onStale` so the
 * caller can plan and review again.
 * @param {{plan: Object, target?: string,
 *   onInstall: (approvals: {native: boolean, executables: string[]},
 *     run: {runId: string, progress: (text: string) => void,
 *       cancelled: () => boolean}) => Promise<*>,
 *   onDismiss: () => void, onDone: (result: *) => void|Promise<void>,
 *   onStale?: () => void|Promise<void>}} options
 * @returns {{element: HTMLElement, close: () => void}}
 */
export function openDirectReview({ plan, target, onInstall, onDismiss, onDone, onStale }) {
  const section = element('section', 'modn-review');
  section.setAttribute('data-modn-protected', 'install-review');
  const summary = element('h2', 'modn-review__summary', 'Install from Nexus Mods');
  const body = element('div', 'modn-review__body');
  const status = element('p', 'modn-review__status');
  status.setAttribute('role', 'status');
  status.dataset.testid = 'nxm-direct-status';
  const list = element('ul', 'modn-review__list');
  list.setAttribute('aria-label', 'File plan');
  const note = element('p', 'modn-review__muted modn-review__approval');
  note.dataset.testid = 'nxm-direct-approval';
  const blockers = plan && Array.isArray(plan.blockers) ? plan.blockers : [];
  renderPlan(plan, blockers, approvalNeedsOf(plan), status, list, note);
  if (target) {
    body.append(element('p', 'modn-review__muted', target));
  }
  body.append(status, list, note);

  const install = element('button', 'modn-review__close', 'Install');
  install.type = 'button';
  install.dataset.testid = 'nxm-direct-install';
  const cancel = element('button', 'modn-review__close', 'Cancel');
  cancel.type = 'button';
  cancel.dataset.testid = 'nxm-direct-close';
  section.append(summary, body, install, cancel);

  let approvals = { native: false, executables: [] };
  let busy = false;
  let skipDismiss = false;
  let currentRunId = null;
  let closeCurrent = null;
  let closeAskCurrent = null;

  function setBusy(flag) {
    busy = flag;
    install.disabled = flag;
  }

  function show() {
    closeCurrent = openPrompt(section, {
      label: 'Install from Nexus Mods',
      onDismiss: () => {
        if (skipDismiss) {
          return;
        }
        if (busy) {
          show();
          status.textContent = 'Installing…';
          return;
        }
        onDismiss();
      },
    });
  }

  let cancelRequested = false;

  cancel.addEventListener('click', () => {
    if (busy) {
      cancelRequested = true;
      if (currentRunId) {
        status.textContent = 'Cancelling…';
        void cancelRun({ runId: currentRunId }).catch(() => {});
      }
      return;
    }
    closePrompt();
    onDismiss();
  });

  async function attempt() {
    if (busy) {
      return;
    }
    const runId = newRunId();
    currentRunId = runId;
    setBusy(true);
    status.classList.remove('modn-review__status--error');
    status.textContent = 'Installing…';
    const progress = (text) => {
      if (busy && currentRunId === runId) {
        status.textContent = text;
      }
    };
    cancelRequested = false;
    const cancelled = () => cancelRequested;
    let result;
    try {
      result = await onInstall(approvals, { runId, progress, cancelled });
    } catch (error) {
      setBusy(false);
      currentRunId = null;
      const code = errorCode(error);
      if (code === 'CANCELLED') {
        status.textContent = 'Cancelled. Nothing changed.';
        status.classList.add('modn-review__status--error');
        return;
      }
      if (code === 'PLAN_STALE' && onStale) {
        closePrompt();
        await onStale();
        return;
      }
      if (code === 'APPROVAL_REQUIRED' || code === 'NATIVE_INJECTOR_NOT_ALLOWED') {
        const granted = await approvalsFrom(error, code, null);
        const added = {
          native: granted.native && !approvals.native,
          executables: granted.executables.filter((path) => !approvals.executables.includes(path)),
        };
        if (added.native || added.executables.length > 0) {
          const merged = {
            native: approvals.native || granted.native,
            executables: [...approvals.executables, ...added.executables],
          };
          skipDismiss = true;
          closeAskCurrent = renderAsk(
            added,
            () => {
              approvals = merged;
              show();
              void attempt();
            },
            () => {
              show();
              status.textContent = 'Approval declined. Nothing changed.';
              status.classList.add('modn-review__status--error');
            },
          );
          skipDismiss = false;
          return;
        }
      }
      status.textContent = messageFor(error);
      status.classList.add('modn-review__status--error');
      return;
    }
    setBusy(false);
    currentRunId = null;
    closePrompt();
    await onDone(result);
  }

  install.addEventListener('click', () => {
    void attempt();
  });

  show();
  return {
    element: section,
    close: () => {
      const askClose = closeAskCurrent;
      closeAskCurrent = null;
      if (askClose) {
        askClose();
      }
      if (closeCurrent) {
        closeCurrent();
      }
    },
  };
}

/**
 * File plan button. It opens the install review in the protected prompt
 * layer and reads the plan on the first open. It never blocks or confirms
 * the one-click operation.
 * @param {{gameId: string, modId: string, path: string}} ctx
 * @returns {HTMLButtonElement}
 */
export function createPlanSection(ctx) {
  const opener = element('button', 'modn-button modn-button--secondary', 'Details');
  opener.type = 'button';
  opener.dataset.testid = 'details-plan';
  opener.setAttribute('aria-haspopup', 'dialog');

  const section = document.createElement('section');
  section.className = 'modn-review';
  section.setAttribute('data-modn-protected', 'install-review');
  const summary = element('h2', 'modn-review__summary', 'Details');
  const body = element('div', 'modn-review__body');
  const status = element('p', 'modn-review__status');
  status.setAttribute('role', 'status');
  const list = element('ul', 'modn-review__list');
  list.setAttribute('aria-label', 'File plan');
  const note = element('p', 'modn-review__muted modn-review__approval');
  note.dataset.testid = 'details-plan-approval';
  const close = element('button', 'modn-review__close', 'Close');
  close.type = 'button';
  close.dataset.testid = 'details-plan-close';
  close.addEventListener('click', closePrompt);
  body.append(status, list, note);
  section.append(summary, body, close);

  let loadStatus = 'idle';

  async function loadPlan() {
    if (loadStatus === 'loading' || loadStatus === 'loaded') {
      return;
    }
    if (!ctx.path) {
      status.textContent = 'Choose an installation first.';
      loadStatus = 'loaded';
      return;
    }
    loadStatus = 'loading';
    status.classList.remove('modn-review__status--error');
    status.textContent = 'Reading the file plan…';
    try {
      const report = await planInstall({
        gameId: ctx.gameId,
        path: ctx.path,
        modId: ctx.modId,
      });
      const plan = planOf(report);
      renderPlan(plan, blockersOf(report, plan), approvalNeeds(report), status, list, note);
      loadStatus = 'loaded';
    } catch (error) {
      status.textContent = messageFor(error);
      status.classList.add('modn-review__status--error');
      loadStatus = 'error';
    }
  }

  opener.addEventListener('click', () => {
    void loadPlan();
    openPrompt(section, { label: 'File plan' });
  });

  return opener;
}
