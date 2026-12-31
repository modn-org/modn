import { planInstall } from '../api.js';
import { messageFor } from '../messages.js';
import { visibleName } from '../path.js';
import { closePrompt, openPrompt } from '../prompt.js';
import { element } from './dom.js';
import { addedMods, archiveText, checksAgain, reasonsOf } from './plan-report.js';
import { BLOCKED_TEXT, openReview } from './review.js';

const EMPTY_TEXT = 'This plan writes no files.';

function operationsOf(plan) {
  return plan && Array.isArray(plan.operations) ? plan.operations : [];
}

/**
 * @param {Object} report the report of an install, or `{approval: {uncovered}}`
 * @returns {string[]} what the user must approve
 */
export function approvalNeeds(report) {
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
  for (const reference of nativeMods) {
    if (reference !== report.package) {
      needs.push(`native code from ${reference}`);
    }
  }
  return needs;
}

/**
 * @param {{destination: string, kind?: string, remove?: boolean}} operation
 * @returns {HTMLElement}
 */
export function operationRow(operation) {
  const removing = operation.kind === 'remove' || operation.remove === true;
  const row = element('li', 'modn-review__row');
  row.dataset.operation = removing ? 'remove' : 'write';
  const path = element('span', 'modn-review__path', visibleName(operation.destination));
  row.append(path, element('span', 'modn-review__tag', removing ? 'Remove' : 'Write'));
  return row;
}

/**
 * Renders one plan's operations, blockers and approval note into the given
 * review elements. Shared by the install review of the mod page and the direct Nexus review.
 * @param {Object|null} plan
 * @param {{code: string, text: string}[]} reasons why Modn refuses the plan
 * @param {string[]} needs
 * @param {HTMLElement} status
 * @param {HTMLElement} list
 * @param {HTMLElement} note
 * @param {string} [empty] the text for a plan without files
 */
export function renderPlan(plan, reasons, needs, status, list, note, empty = EMPTY_TEXT) {
  const operations = operationsOf(plan);
  list.replaceChildren();
  if (operations.length === 0) {
    const line = element('li', 'modn-review__muted', empty);
    line.dataset.testid = 'details-plan-empty';
    list.append(line);
  }
  for (const operation of operations) {
    if (operation && typeof operation === 'object') {
      list.append(operationRow(operation));
    }
  }
  for (const path of Array.isArray(plan?.kept_settings) ? plan.kept_settings : []) {
    list.append(element('li', 'modn-review__muted', `Keeps your ${visibleName(path)}`));
  }
  for (const { code, text } of reasons) {
    const reason = element('li', 'modn-review__blocker', text);
    reason.dataset.code = code;
    list.append(reason);
  }
  note.textContent =
    needs.length > 0 ? `Approval needed: ${needs.join(', ')}.` : 'No approval needed.';
  status.classList.toggle('modn-review__status--error', reasons.length > 0);
  if (reasons.length > 0) {
    status.textContent = BLOCKED_TEXT;
  } else {
    status.textContent = operations.length === 1 ? '1 file' : `${operations.length} files`;
  }
}

/**
 * @param {{code: string, executable?: string}[]} blockers
 * @returns {{native_injector: boolean, executables: string[]}} the programs
 *   that an approval can allow
 */
function uncoveredOf(blockers) {
  const executables = blockers
    .filter((blocker) => blocker && blocker.code === 'EXECUTABLE_PAYLOAD')
    .map((blocker) => blocker.executable)
    .filter((path) => typeof path === 'string' && path.length > 0);
  return { native_injector: false, executables };
}

/**
 * The protected review of one direct Nexus install: the plan's files and
 * blockers, with Install and Cancel. Closing without installing dismisses the
 * handle, so Rust forgets the link.
 * @param {{plan: Object, target?: string} & import('./review.js').ReviewActions} options
 * @returns {{element: HTMLElement, close: () => void}}
 */
export function openDirectReview({ plan, target, ...actions }) {
  const status = element('p', 'modn-review__status');
  const list = element('ul', 'modn-review__list');
  list.setAttribute('aria-label', 'File plan');
  const note = element('p', 'modn-review__muted modn-review__approval');
  note.dataset.testid = 'nxm-direct-approval';
  const blockers = plan && Array.isArray(plan.blockers) ? plan.blockers : [];
  const approval = { uncovered: uncoveredOf(blockers) };
  renderPlan(plan, reasonsOf({ plan, approval }), approvalNeeds({ approval }), status, list, note);
  return openReview({
    title: 'Install from Nexus Mods',
    label: 'Install',
    testId: 'nxm-direct',
    status,
    content: [...(target ? [element('p', 'modn-review__muted', target)] : []), status, list, note],
    approval,
    ...actions,
  });
}

/**
 * Reads the install plan of one mod once and shares the answer. The next
 * request reads again after a failed read or after `forget`.
 * @param {{gameId: string, modId: string, path: string}} ctx
 * @returns {{read: () => Promise<{plan: Object|null, operations: Object[], missing: string,
 *   reasons: {code: string, text: string}[], needs: string[], added: number,
 *   checksAgain: boolean}>,
 *   forget: () => void}}
 *   `missing` says that the files are not known yet; `added` counts the
 *   required mods that the install also installs.
 */
export function createPlanReader({ gameId, modId, path }) {
  let answer = null;

  async function readPlan() {
    const report = await planInstall({ gameId, path, modId });
    const plan = report?.plan ?? null;
    return {
      plan,
      operations: operationsOf(plan),
      missing: archiveText(report),
      reasons: reasonsOf(report),
      needs: approvalNeeds(report),
      added: addedMods(report),
      checksAgain: checksAgain(report),
    };
  }

  return {
    read() {
      answer ??= readPlan().catch((error) => {
        answer = null;
        throw error;
      });
      return answer;
    },
    forget() {
      answer = null;
    },
  };
}

/**
 * Button that opens the install review in the protected prompt layer. It never
 * blocks or confirms the one-click operation.
 * @param {() => Promise<Object>} read the plan reader of the mod
 * @returns {HTMLButtonElement}
 */
export function createPlanReview(read) {
  const opener = element(
    'button',
    'modn-button modn-button--secondary',
    'Review the install plan',
  );
  opener.type = 'button';
  opener.dataset.testid = 'details-plan';
  opener.setAttribute('aria-haspopup', 'dialog');

  const section = element('section', 'modn-review');
  section.setAttribute('data-modn-protected', 'install-review');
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
  section.append(element('h2', 'modn-review__summary', 'Install plan'), body, close);

  async function showPlan() {
    status.classList.remove('modn-review__status--error');
    status.textContent = 'Reading the file plan…';
    try {
      const { plan, missing, reasons, needs } = await read();
      renderPlan(plan, reasons, needs, status, list, note, missing || undefined);
      if (missing && reasons.length === 0) {
        status.textContent = 'The files are not known yet.';
      }
      if (missing && needs.length === 0) {
        note.textContent = 'Modn asks for an approval when the archive needs one.';
      }
    } catch (error) {
      status.textContent = messageFor(error);
      status.classList.add('modn-review__status--error');
    }
  }

  opener.addEventListener('click', () => {
    void showPlan();
    openPrompt(section, { label: 'File plan' });
  });

  return opener;
}
