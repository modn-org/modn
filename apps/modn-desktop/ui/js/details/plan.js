import { planInstall } from '../api.js';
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

function renderPlan(plan, blockers, needs, status, list, note) {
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
