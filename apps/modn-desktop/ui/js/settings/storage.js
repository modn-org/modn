import { cacheStatus, pruneCache } from '../api.js';
import { button, element } from '../home/dom.js';
import { messageFor } from '../messages.js';

export function formatBytes(bytes) {
  const value = Number(bytes) || 0;
  if (value < 1024) {
    return `${value} B`;
  }
  const units = ['KiB', 'MiB', 'GiB'];
  let scaled = value / 1024;
  let unit = 0;
  while (scaled >= 1024 && unit < units.length - 1) {
    scaled /= 1024;
    unit += 1;
  }
  return `${scaled.toFixed(1)} ${units[unit]}`;
}

function archiveLabel(count) {
  return `${count} ${count === 1 ? 'archive' : 'archives'}`;
}

/**
 * Storage section: download cache size and confirmed removal of unused archives.
 * @param {{status?: typeof cacheStatus, prune?: typeof pruneCache}} [api]
 * @returns {HTMLElement}
 */
export function createStorageSection(api = {}) {
  const fetchStatus = api.status ?? cacheStatus;
  const runPrune = api.prune ?? pruneCache;

  const card = element('section', 'modn-card modn-settings__section');
  card.dataset.testid = 'settings-storage';
  card.setAttribute('aria-label', 'Storage');
  card.append(element('h2', undefined, 'Storage'));

  const sizeLine = element('p', undefined, 'Checking download cache…');
  sizeLine.dataset.testid = 'settings-cache-size';
  const unusedLine = element('p', 'modn-muted', '');
  unusedLine.dataset.testid = 'settings-cache-unused';
  const localLine = element('p', 'modn-muted', '');
  localLine.dataset.testid = 'settings-cache-local';
  const warning = element(
    'p',
    'modn-muted',
    'Removing unused archives keeps installed mods intact. Modn keeps an archive that an undo needs and that it cannot download again. Another undo may need a new download.',
  );
  const note = element('p', 'modn-muted', '');
  note.dataset.testid = 'settings-cache-note';
  note.setAttribute('role', 'status');

  const actions = element('div', 'modn-settings__actions');
  const pruneButton = button(
    'Remove unused archives',
    'settings-cache-prune',
    'Remove unused cached archives after confirmation',
    'modn-button modn-button--secondary',
  );
  pruneButton.disabled = true;
  actions.append(pruneButton);

  card.append(sizeLine, localLine, unusedLine, warning, actions, note);

  let latest = { unusedCount: 0 };

  function renderCache(summary) {
    latest = summary;
    sizeLine.textContent = `Download cache: ${formatBytes(summary.bytes)} (${archiveLabel(summary.count)})`;
    localLine.textContent =
      summary.localCount > 0
        ? `Copies of archives that you installed from a file: ${formatBytes(summary.localBytes)} (${archiveLabel(summary.localCount)}). Modn keeps them so that it can turn these mods on again or undo a change.`
        : '';
    unusedLine.textContent =
      summary.unusedCount > 0
        ? `Unused: ${formatBytes(summary.unusedBytes)} (${archiveLabel(summary.unusedCount)})`
        : 'No unused archives in cache.';
    pruneButton.disabled = summary.unusedCount === 0;
  }

  async function load() {
    pruneButton.disabled = true;
    try {
      const summary = await fetchStatus();
      renderCache({
        bytes: Number(summary?.bytes) || 0,
        count: Number(summary?.count) || 0,
        unusedBytes: Number(summary?.unusedBytes) || 0,
        unusedCount: Number(summary?.unusedCount) || 0,
        localBytes: Number(summary?.localBytes) || 0,
        localCount: Number(summary?.localCount) || 0,
      });
    } catch (error) {
      sizeLine.textContent = 'Download cache status unavailable.';
      unusedLine.textContent = '';
      localLine.textContent = '';
      note.textContent = messageFor(error);
    }
  }

  pruneButton.addEventListener('click', async () => {
    pruneButton.disabled = true;
    note.textContent = '';
    try {
      const result = await runPrune();
      if (!result?.confirmed) {
        pruneButton.disabled = latest.unusedCount === 0;
        return;
      }
      const removed = Number(result.removedCount) || 0;
      const freed = Number(result.removedBytes) || 0;
      note.textContent =
        removed > 0
          ? `Removed ${archiveLabel(removed)} (${formatBytes(freed)} freed).`
          : 'No unused archives were removed.';
      await load();
    } catch (error) {
      await load();
      note.textContent = messageFor(error);
    }
  });

  card.ready = load();
  return card;
}
