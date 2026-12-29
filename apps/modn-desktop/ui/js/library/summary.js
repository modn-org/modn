import { updatable } from './data.js';
import { element } from './dom.js';
import { pageHref } from './pages.js';

function plural(count, one, many) {
  return count === 1 ? one : many;
}

/**
 * The counts on the Home page of a game. Each count links to the page that
 * shows its mods.
 * @param {{gameId: string, path: string}} ctx
 * @returns {{element: HTMLElement,
 *   show: (models: import('./data.js').LibraryModel[]) => void}}
 */
export function createSummary(ctx) {
  const list = element('ul', 'modn-library__summary');
  list.dataset.testid = 'library-summary';

  function entry(page, testId, count, label) {
    const item = element('li');
    const link = element('a', 'modn-library__stat');
    link.href = pageHref(ctx, page);
    link.dataset.testid = testId;
    link.append(
      element('strong', 'modn-library__stat-count', String(count)),
      element('span', 'modn-library__stat-label', ` ${label}`),
    );
    item.append(link);
    return item;
  }

  function show(models) {
    const installed = models.filter((model) => model.installedPackage).length;
    const updates = updatable(models).length;
    const available = models.length - installed;
    list.replaceChildren(
      entry('installed', 'summary-installed', installed, plural(installed, 'installed mod', 'installed mods')),
      entry('installed', 'summary-updates', updates, plural(updates, 'update', 'updates')),
      entry('browse', 'summary-available', available, plural(available, 'mod to install', 'mods to install')),
    );
  }

  return { element: list, show };
}
