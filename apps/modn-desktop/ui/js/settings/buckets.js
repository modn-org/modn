import { bucketStatus, updateMainBucket } from '../api.js';
import { element } from '../home/dom.js';
import { messageFor } from '../messages.js';
import { createOperationButton } from '../op-button.js';
import { catalogUpdateText } from './catalog-result.js';

function versionLabel(status) {
  if (!status || !status.present) {
    return 'Not downloaded yet';
  }
  const parts = [];
  if (status.release) {
    parts.push(status.release);
  } else if (status.digest) {
    parts.push(status.digest.slice(0, 12));
  }
  if (typeof status.sequence === 'number') {
    parts.push(`#${status.sequence}`);
  }
  return parts.length > 0 ? parts.join(' · ') : 'Installed';
}

function updatedLabel(updatedAt) {
  if (!updatedAt) {
    return 'Last updated: unknown';
  }
  const parsed = new Date(updatedAt);
  if (Number.isNaN(parsed.getTime())) {
    return `Last updated: ${updatedAt}`;
  }
  return `Last updated: ${parsed.toLocaleString()}`;
}

/**
 * Buckets section: official `main` catalog status, progress update button, and
 * any registered community or local buckets.
 * @param {{status?: typeof bucketStatus, update?: typeof updateMainBucket}} [api]
 * @returns {HTMLElement}
 */
export function createBucketsSection(api = {}) {
  const fetchStatus = api.status ?? bucketStatus;
  const runUpdate = api.update ?? updateMainBucket;

  const card = element('section', 'modn-card modn-settings__section');
  card.dataset.testid = 'settings-buckets';
  card.setAttribute('aria-label', 'Buckets');
  card.append(element('h2', undefined, 'Buckets'));

  const meta = element('div', 'modn-settings__meta');
  const versionLine = element('p', undefined, 'Official catalog (main): checking…');
  versionLine.dataset.testid = 'settings-main-version';
  const updatedLine = element('p', 'modn-muted', '');
  updatedLine.dataset.testid = 'settings-main-updated';
  meta.append(versionLine, updatedLine);

  const note = element('p', 'modn-muted', '');
  note.dataset.testid = 'settings-buckets-note';
  note.setAttribute('role', 'status');

  const actions = element('div', 'modn-settings__actions');
  const updateButton = createOperationButton({
    label: 'Update main catalog',
    action: 'Catalog update',
    testId: 'settings-bucket-update',
    ariaLabel: 'Update the official main catalog',
    offerUndo: false,
    run: ({ runId }) => runUpdate({ runId }),
    onStateChange: (name) => {
      if (name === 'preparing') {
        note.textContent = '';
      }
    },
    onCommitted: (result) => {
      note.textContent = catalogUpdateText(result);
    },
    onSettled: load,
    onError: (message) => {
      note.textContent = message;
    },
  });
  actions.append(updateButton.element);

  const extraList = element('ul', 'modn-list');
  extraList.dataset.testid = 'settings-registered-buckets';
  extraList.hidden = true;

  card.append(meta, actions, note, extraList);

  async function load() {
    try {
      const status = await fetchStatus();
      versionLine.textContent = `Official catalog (main): ${versionLabel(status)}`;
      updatedLine.textContent = status?.present
        ? updatedLabel(status.updated_at)
        : 'Download the signed official catalog to browse and manage mods.';
      const registered = Array.isArray(status?.buckets) ? status.buckets : [];
      extraList.replaceChildren();
      if (registered.length > 0) {
        for (const bucket of registered) {
          const row = element('li', 'modn-row');
          const text = element('div', 'modn-row__text');
          text.append(element('span', undefined, `${bucket.name}: ${bucket.title || bucket.name}`));
          if (bucket.error) {
            text.append(
              element('span', 'modn-muted', `Modn cannot read this bucket: ${bucket.error}`),
            );
          } else if (bucket.source_kind) {
            text.append(element('span', 'modn-muted', bucket.source_kind));
          }
          row.append(text);
          extraList.append(row);
        }
        extraList.hidden = false;
      } else {
        extraList.hidden = true;
      }
    } catch (error) {
      versionLine.textContent = 'Official catalog (main): unavailable';
      updatedLine.textContent = '';
      note.textContent = messageFor(error);
    }
  }

  card.ready = load();
  card.destroy = () => {
    void updateButton.cancel();
    updateButton.destroy();
  };
  return card;
}
