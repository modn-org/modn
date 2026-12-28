import { planInstall } from '../api.js';
import { renderAsk } from '../library/ask.js';
import { messageFor } from '../messages.js';
import { createOperationRuntime, isOperationActive } from '../operation-runtime.js';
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
  const approval =
    report.approval && typeof report.approval === 'object' ? report.approval : {};
  const nativeMods = Array.isArray(report.unapproved_native_injectors)
    ? report.unapproved_native_injectors
    : [];
  const uncovered =
    approval.uncovered && typeof approval.uncovered === 'object' ? approval.uncovered : {};
  const needs = [];
  if (uncovered.native_injector === true || nativeMods.includes(report.package)) {
    needs.push('native code');
  }
  const executables = Array.isArray(uncovered.executables) ? uncovered.executables.length : 0;
  if (executables > 0) {
    needs.push(executables === 1 ? '1 executable' : `${executables} executables`);
  }
  if (needs.length === 0 && approval.required === true) {
    needs.push('this mod');
  }
  for (const reference of nativeMods) {
    if (reference !== report.package) {
      needs.push(`native code from ${reference}`);
    }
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

function uncoveredOf(blockers) {
  const executables = blockers
    .filter((blocker) => blocker && blocker.code === 'EXECUTABLE_PAYLOAD')
    .map((blocker) => blocker.executable)
    .filter((path) => typeof path === 'string' && path.length > 0);
  return { native_injector: false, executables };
}

function busyText(state) {
  switch (state.name) {
    case 'preparing':
      return 'Installing…';
    case 'running':
      return state.detail ? `Installing… ${state.detail}` : 'Installing…';
    case 'cancelling':
      return 'Cancelling…';
    case 'finishing':
      return 'Finishing...';
    default:
      return '';
  }
}

/**
 * The protected review of one direct Nexus install: the plan's files and
 * blockers, with Install and Cancel. Install commits the reviewed plan in
 * Rust; an approval refusal opens the protected approval ask and resends
 * with the granted approvals. Declining keeps the previous approvals.
 * Closing without installing dismisses the handle, so Rust forgets the
 * link. A stale plan (`PLAN_STALE`) hands back through `onStale` so the
 * caller can plan and review again. `close` stops an install that has not
 * started its write; a started write runs to its end.
 * @param {{plan: Object, target?: string,
 *   onInstall: (approvals: {native: boolean, executables: string[]},
 *     run: {runId: string}) => Promise<*>,
 *   onDismiss: () => void, onDone: () => void|Promise<void>,
 *   onStale?: () => void|Promise<void>,
 *   launchUndo?: ((operationId: string) => void)|null}} options
 * @returns {{element: HTMLElement, close: () => void}}
 */
export function openDirectReview({
  plan,
  target,
  onInstall,
  onDismiss,
  onDone,
  onStale = null,
  launchUndo = null,
}) {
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
  const approval = { uncovered: uncoveredOf(blockers) };
  renderPlan(plan, blockers, approvalNeeds({ approval }), status, list, note);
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
  let committed = false;
  let closed = false;
  let skipDismiss = false;
  let closeCurrent = () => {};

  function fail(message) {
    status.textContent = message;
    status.classList.add('modn-review__status--error');
  }

  function render(state) {
    install.disabled = state.name !== 'idle';
    cancel.disabled = state.name !== 'idle' && state.name !== 'running';
    const text = busyText(state);
    if (text) {
      status.classList.remove('modn-review__status--error');
      status.textContent = text;
    }
  }

  function show() {
    closeCurrent = openPrompt(section, {
      label: 'Install from Nexus Mods',
      onDismiss: () => {
        if (skipDismiss) {
          return;
        }
        if (isOperationActive(runtime.state().name)) {
          show();
          return;
        }
        onDismiss();
      },
    });
  }

  const runtime = createOperationRuntime({
    label: 'Install',
    action: 'Install',
    ask: true,
    plan: async () => ({ approval }),
    run: (request) => {
      approvals = request.approvals;
      return onInstall(request.approvals, { runId: request.runId });
    },
    render,
    notify: fail,
    openAsk: (added, onAllow, onDecline) => {
      if (closed) {
        return null;
      }
      skipDismiss = true;
      const closeAsk = renderAsk(
        added,
        () => {
          show();
          onAllow();
        },
        () => {
          show();
          onDecline();
        },
      );
      skipDismiss = false;
      return closeAsk;
    },
    launchUndo,
    offerUndo: Boolean(launchUndo),
    onCommitted: () => {
      committed = true;
      closeCurrent();
    },
    onSettled: () => (committed ? onDone() : undefined),
    onBlocked: (reason, code) => {
      if (code === 'PLAN_STALE' && onStale) {
        closeCurrent();
        void onStale();
        return;
      }
      runtime.reset();
      fail(reason);
    },
    onDeclined: () => fail('Approval declined. Nothing changed.'),
  });

  cancel.addEventListener('click', () => {
    if (runtime.state().name === 'running') {
      void runtime.cancel();
      return;
    }
    closeCurrent();
    onDismiss();
  });

  install.addEventListener('click', () => {
    void runtime.start({ approvals });
  });

  show();
  return {
    element: section,
    close: () => {
      closed = true;
      const { name, writeStarted } = runtime.state();
      if (name === 'asking' || !writeStarted) {
        runtime.destroy();
      }
      closeCurrent();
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
