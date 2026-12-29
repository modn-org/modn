import { updatable } from './data.js';
import { element } from './dom.js';
import { pageHref } from './pages.js';

/**
 * The counts on the Home page of a game. Each count links to the page that
 * shows its mods. They stay hidden until the first `show`.
 * @param {{gameId: string, path: string}} ctx
 * @returns {{element: HTMLElement,
 *   show: (models: import('./data.js').LibraryModel[]) => void}}
 */
export function createSummary(ctx) {
  const list = element('ul', 'modn-library__summary');
  list.dataset.testid = 'library-summary';

  list.hidden = true;

  function entry(page, testId) {
    const item = element('li');
    const link = element('a', 'modn-library__stat');
    link.href = pageHref(ctx, page);
    link.dataset.testid = testId;
    const count = element('strong', 'modn-library__stat-count');
    const label = element('span', 'modn-library__stat-label');
    link.append(count, label);
    item.append(link);
    list.append(item);
    return (number, one, many) => {
      count.textContent = String(number);
      label.textContent = ` ${number === 1 ? one : many}`;
    };
  }

  const showInstalled = entry('installed', 'summary-installed');
  const showUpdates = entry('installed', 'summary-updates');
  const showAvailable = entry('browse', 'summary-available');

  function show(models) {
    const installed = models.filter((model) => model.installedPackage).length;
    showInstalled(installed, 'installed mod', 'installed mods');
    showUpdates(updatable(models).length, 'update', 'updates');
    showAvailable(models.length - installed, 'mod to install', 'mods to install');
    list.hidden = false;
  }

  return { element: list, show };
}
