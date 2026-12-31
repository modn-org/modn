import { element } from '../details/dom.js';
import { approvalNeeds, operationRow } from '../details/plan.js';
import { reasonsOf } from '../details/plan-report.js';
import { BLOCKED_TEXT, openReview } from '../details/review.js';
import { visibleName } from '../path.js';

const FILES = ['file', 'files'];
const MODS = ['mod', 'mods'];

function count(number, [one, many]) {
  return `${number} ${number === 1 ? one : many}`;
}

function list(value) {
  return Array.isArray(value) ? value : [];
}

function codeFiles(label, files) {
  if (files.length === 0) {
    return [];
  }
  const names = element('ul', 'modn-review__list');
  names.append(...files.map((name) => element('li', 'modn-review__path', visibleName(name))));
  return [element('p', 'modn-review__muted', label), names];
}

function packageItem(item, programs) {
  const row = element('li', 'modn-review__body');
  row.dataset.testid = `online-review-${item.package}`;
  const head = element('div', 'modn-review__row');
  const change = item.replaced_version ? `Update from ${item.replaced_version}` : 'Install';
  head.append(
    element('span', 'modn-review__path', `${item.package} ${item.version}`),
    element('span', 'modn-review__tag', change),
  );
  row.append(head);
  const operations = list(item.plan?.operations);
  const targets = operations.map(({ destination }) => destination);
  row.append(
    ...codeFiles('Plug-in code', list(item.plugins)),
    ...codeFiles('Native code', list(item.native_libraries)),
    ...codeFiles('Programs', targets.filter((path) => programs.includes(path))),
  );
  for (const { destination, replaced_package: other } of list(item.plan?.overrides)) {
    const name = visibleName(item.replaced_names?.[other] ?? other);
    const text = `Replaces ${visibleName(destination)} of ${name}`;
    row.append(element('p', 'modn-review__muted', text));
  }
  for (const path of list(item.plan?.kept_settings)) {
    row.append(element('p', 'modn-review__muted', `Keeps your ${visibleName(path)}`));
  }
  if (operations.length > 0) {
    const files = element('details', 'modn-review__muted');
    const names = element('ul', 'modn-review__list');
    names.append(...operations.map(operationRow));
    files.append(element('summary', 'modn-review__muted', count(operations.length, FILES)), names);
    row.append(files);
  }
  const reasons = reasonsOf({ plan: item.plan });
  for (const { code, text } of reasons) {
    const reason = element('p', 'modn-review__blocker', text);
    reason.dataset.code = code;
    row.append(reason);
  }
  return { row, files: operations.length };
}

function refuseWithout(approvals, uncovered) {
  const native = uncovered.native_injector && !approvals.native;
  const executables = uncovered.executables.filter((path) => !approvals.executables.includes(path));
  if (native || executables.length > 0) {
    throw {
      code: 'APPROVAL_REQUIRED',
      approval: { nativeInjector: native, executables, complete: true },
    };
  }
}

/**
 * The protected review of one install or update from the online mod site:
 * every mod that changes, with its code, its files and the reasons that block
 * it. The plan already holds the programs that need an approval, so the review
 * shows all that the approved install writes. The main button asks for the
 * approvals, and then sends them with the identity of this review.
 * @param {{report: Awaited<ReturnType<typeof import('../api.js').reviewOnline>>,
 *   name: string, site: string, change: 'install'|'update', target: string,
 *   onInstall: (approvals: {native: boolean, executables: string[]},
 *     run: {runId: string}) => Promise<*>}
 *   & Omit<import('../details/review.js').ReviewActions, 'onInstall'>} options
 * @returns {{element: HTMLElement, close: () => void}}
 */
export function openOnlineReview({ report, name, site, change, target, onInstall, ...actions }) {
  const packages = list(report.packages);
  const uncovered = {
    native_injector: packages.some((item) => list(item.native_libraries).length > 0),
    executables: list(report.executables),
  };
  const items = packages.map((item) => packageItem(item, uncovered.executables));
  const blocked = report.reviewable !== true;
  const files = items.reduce((sum, item) => sum + item.files, 0);

  const status = element('p', 'modn-review__status');
  status.classList.toggle('modn-review__status--error', blocked);
  status.textContent = blocked
    ? BLOCKED_TEXT
    : `${count(items.length, MODS)}, ${count(files, FILES)}`;
  const mods = element('ul', 'modn-review__list');
  mods.setAttribute('aria-label', 'Mods that change');
  mods.append(...items.map(({ row }) => row));
  const content = [
    element('p', 'modn-review__muted', target),
    element(
      'p',
      'modn-review__approval',
      `Modn does not review the mods of ${site}. A mod runs with all rights of the game.`,
    ),
    status,
    mods,
  ];
  if (packages.some((item) => !item.known_blake3)) {
    content.push(element(
      'p',
      'modn-review__muted',
      `${site} gives no checksum, so Modn cannot check a first download. Modn refuses other bytes for the same version later.`,
    ));
  }
  const approval = { uncovered };
  const needs = approvalNeeds({ approval });
  const note = element(
    'p',
    'modn-review__muted modn-review__approval',
    needs.length > 0 ? `Approval needed: ${needs.join(', ')}.` : 'No approval needed.',
  );
  note.dataset.testid = 'online-review-approval';
  content.push(note);

  const isUpdate = change === 'update';
  return openReview({
    title: `${isUpdate ? 'Update' : 'Install'} ${name} from ${site}`,
    label: isUpdate ? 'Update' : 'Install',
    busy: isUpdate ? 'Updating' : 'Installing',
    testId: 'online-review',
    status,
    content,
    approval,
    blocked,
    onInstall: async (approvals, run) => {
      refuseWithout(approvals, uncovered);
      return onInstall(approvals, run);
    },
    ...actions,
  });
}
