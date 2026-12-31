import { messageFor } from '../messages.js';
import { createSharedFiles } from './conflicts.js';
import { element } from './dom.js';
import { createPlanReader, createPlanReview } from './plan.js';

const SIZE = new Intl.NumberFormat('en', { maximumFractionDigits: 1 });

function sizeText(bytes) {
  if (bytes < 1024) {
    return `${bytes} B`;
  }
  return bytes < 1024 * 1024
    ? `${SIZE.format(bytes / 1024)} KiB`
    : `${SIZE.format(bytes / (1024 * 1024))} MiB`;
}

function countText(files) {
  const total = files.reduce((sum, file) => sum + (file.bytes || 0), 0);
  return `${files.length === 1 ? '1 file' : `${files.length} files`} · ${sizeText(total)}`;
}

function summaryOf({ operations, missing, reasons, needs, added, checksAgain }) {
  if (reasons.length > 0) {
    return 'Modn blocked this plan.';
  }
  const parts = [];
  if (missing) {
    parts.push(missing);
  } else if (operations.length > 0 || (needs.length === 0 && !checksAgain)) {
    parts.push(`An install writes ${countText(operations)}.`);
  }
  if (added > 0) {
    parts.push(`It also installs ${added === 1 ? '1 required mod' : `${added} required mods`}.`);
  }
  if (checksAgain) {
    parts.push('Modn checks the files of this mod again after that.');
  }
  if (needs.length > 0) {
    parts.push(`Modn asks for your approval first: ${needs.join(', ')}.`);
  }
  return parts.join(' ');
}

function fileRow(path, bytes) {
  const row = element('li', 'modn-files__row');
  row.append(element('span', 'modn-files__path', path));
  if (typeof bytes === 'number') {
    row.append(element('span', 'modn-muted', sizeText(bytes)));
  }
  return row;
}

/**
 * The files of a mod: the ones that Modn owns for an installed mod, or the
 * ones that an install writes. An installed mod also shows the files that it
 * shares with other mods. The install review stays in the protected
 * prompt layer; this list repeats its files and its reasons for a refusal.
 * @param {{gameId: string, modId: string, path: string}} ctx
 * @returns {{element: HTMLElement, show: (model: Object) => Promise<void>,
 *   forget: () => void}} `forget` drops the plan, so the next `show` reads it again
 */
export function createFiles(ctx) {
  const panel = element('div', 'modn-details__panel');
  const status = element('p', 'modn-status');
  status.dataset.testid = 'files-status';
  status.setAttribute('role', 'status');
  const list = element('ul', 'modn-files');
  list.dataset.testid = 'files-list';
  const plan = createPlanReader(ctx);
  const review = createPlanReview(plan.read);
  let latest = 0;
  const shared = createSharedFiles(ctx);
  panel.append(status, shared.element, list, review);

  function showOwned({ files = [], directories = [] }) {
    list.setAttribute('aria-label', 'Installed files');
    status.textContent = `Modn owns ${countText(files)}.`;
    list.replaceChildren(
      ...files.map((file) => fileRow(file.destination, file.bytes)),
      ...directories.map((path) => fileRow(`${path}/`)),
    );
  }

  async function showPlan() {
    list.setAttribute('aria-label', 'Files that an install writes');
    status.textContent = 'Reading the install plan…';
    const turn = ++latest;
    try {
      const answer = await plan.read();
      if (turn !== latest) {
        return;
      }
      status.textContent = summaryOf(answer);
      list.replaceChildren(
        ...answer.reasons.map(({ text }) => element('li', 'modn-files__blocker', text)),
        ...answer.operations.map((operation) => fileRow(operation.destination, operation.bytes)),
      );
    } catch (error) {
      if (turn !== latest) {
        return;
      }
      status.classList.add('modn-status--error');
      status.textContent = messageFor(error);
    }
  }

  return {
    element: panel,
    forget: plan.forget,
    async show(model) {
      status.classList.remove('modn-status--error');
      review.hidden = !model.entry;
      void shared.show(model.installed?.id ?? null);
      if (model.installed) {
        showOwned(model.installed);
      } else if (model.entry) {
        await showPlan();
      } else {
        status.textContent = 'Modn has no file list for this mod.';
      }
    },
  };
}
