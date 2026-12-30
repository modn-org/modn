import { element } from './home/dom.js';
import { createImageSetting } from './home/image-setting.js';
import { createNxmSetting } from './home/nxm-setting.js';
import { createAccountsSection } from './settings/accounts.js';
import { createAppearanceSection } from './settings/appearance.js';
import { createBucketsSection } from './settings/buckets.js';
import { createStorageSection } from './settings/storage.js';
import { createUpdatesSection } from './settings/updates.js';

/**
 * Settings screen: buckets, Nexus account, download cache storage, appearance,
 * automatic mod images, `nxm://` handler, and update channel preferences.
 * The sections load after this returns, and `ready` of the view settles then.
 * @param {HTMLElement} root
 * @param {Object} [_ctx]
 * @param {AbortSignal} [signal]
 */
export async function render(root, _ctx, signal) {
  const view = element('div', 'modn-view modn-settings');
  const header = element('header', 'modn-view__header');
  const titles = element('div', 'modn-row__text');
  titles.append(element('h1', undefined, 'Settings'));
  titles.append(
    element('p', 'modn-muted', 'Catalogs, accounts, storage, appearance, and updates.'),
  );
  header.append(titles);

  const sections = element('div', 'modn-settings__sections');
  const buckets = createBucketsSection();
  const accounts = createAccountsSection();
  const storage = createStorageSection();
  const appearance = createAppearanceSection();
  const images = createImageSetting();
  const nxm = createNxmSetting();
  const updates = createUpdatesSection();

  sections.append(buckets, accounts, storage, appearance, images, nxm, updates);
  view.append(header, sections);
  root.append(view);

  const cleanups = [buckets.destroy, accounts.destroy, appearance.destroy, updates.destroy];
  if (signal) {
    signal.addEventListener(
      'abort',
      () => {
        for (const cleanup of cleanups) {
          cleanup();
        }
      },
      { once: true },
    );
  }

  view.ready = Promise.allSettled([
    buckets.ready,
    accounts.ready,
    storage.ready,
    images.ready,
    nxm.ready,
    updates.ready,
  ]);
}
