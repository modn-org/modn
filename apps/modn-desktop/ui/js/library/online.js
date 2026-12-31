import { loadOnlineImages, onlineCategories, searchOnline } from '../api.js';
import { messageFor } from '../messages.js';
import { element } from './dom.js';
import { createOnlineSidebar } from './online-sidebar.js';
import { createOnlineTile } from './online-tile.js';
import { createSortPicker } from './sidebar.js';
import { createThumbnails } from './thumbnails.js';

const SORT_LABELS = {
  updated: 'Last updated',
  newest: 'Newest',
  downloads: 'Most downloads',
  rating: 'Best rating',
};

/**
 * @param {number|null} seconds age of a stored answer, null for a fresh one
 * @param {string} site
 * @returns {string}
 */
export function staleText(seconds, site) {
  if (seconds === null) {
    return '';
  }
  const minutes = Math.ceil(seconds / 60);
  const [count, unit] = [
    [minutes / 1440, 'days'],
    [minutes / 60, 'hours'],
  ].find(([value]) => value >= 2) || [minutes, 'minutes'];
  const age = minutes <= 1 ? 'a minute' : `${Math.floor(count)} ${unit}`;
  return `${site} does not answer. This is what it said ${age} ago.`;
}

/**
 * @param {{gameId: string}} ctx
 * @returns {{keyOf: Function, has: Function, load: Function}} the images of
 *   online mods for `createThumbnails`
 */
export function onlineImages(ctx) {
  return {
    keyOf: (entry) => entry.image_url,
    has: (entry) => entry.image_url !== null,
    load: async (entries, batchId) => {
      const urls = entries.map((entry) => entry.image_url);
      const files = await loadOnlineImages({ gameId: ctx.gameId, urls, batchId });
      return files.map(({ url, src }) => ({ key: url, src }));
    },
  };
}

/**
 * The page of the online mod site of a game: search, filters and a grid.
 * @param {{gameId: string, path: string}} ctx
 * @param {{
 *   onChange: (change: Partial<import('./online-filters.js').OnlineFilters>) => void,
 *   hrefOf: (page: number) => string,
 *   signal?: AbortSignal|null,
 * }} options
 */
export function createOnline(ctx, { onChange, hrefOf, signal = null }) {
  const page = element('div', 'modn-library__listing');
  const sidebar = createOnlineSidebar(onChange);
  const results = element('div', 'modn-library__results');
  const notice = element('p', 'modn-muted');
  notice.dataset.testid = 'online-notice';
  const status = element('p', 'modn-status');
  status.setAttribute('role', 'status');
  status.dataset.testid = 'online-status';
  const retry = element('button', 'modn-button modn-button--secondary', 'Try again');
  retry.type = 'button';
  retry.dataset.testid = 'online-retry';
  retry.hidden = true;
  const failure = element('div', 'modn-actions');
  failure.append(status, retry);
  const count = element('p', 'modn-library__count');
  count.setAttribute('role', 'status');
  count.dataset.testid = 'online-count';
  const sort = createSortPicker((value) => onChange({ ...sidebar.typed(), sort: value }), SORT_LABELS, 'online-sort');
  const toolbar = element('div', 'modn-library__toolbar');
  toolbar.append(count, sort.element);
  const grid = element('ul', 'modn-grid modn-library__grid');
  grid.dataset.testid = 'online-grid';
  grid.setAttribute('aria-label', 'Online mods');
  const pager = element('nav', 'modn-library__pager');
  pager.setAttribute('aria-label', 'Pages of online mods');
  pager.dataset.testid = 'online-pager';
  pager.hidden = true;
  results.append(notice, failure, toolbar, grid, pager);
  page.append(sidebar.element, results);

  const thumbnails = createThumbnails(ctx, onlineImages(ctx));
  let site = 'The site';
  let filters = null;
  let latest = 0;
  let hasCategories = false;

  status.tabIndex = -1;
  retry.addEventListener('click', () => {
    status.focus();
    void show(filters);
  });

  function step(label, testId, target, reachable) {
    if (!reachable) {
      return element('span', 'modn-library__pager-step modn-muted', label);
    }
    const link = element('a', 'modn-library__pager-step modn-link', label);
    link.href = hrefOf(target);
    link.dataset.testid = testId;
    return link;
  }

  function showPager(current, hasMore) {
    pager.hidden = current === 1 && !hasMore;
    pager.replaceChildren(
      step('Previous page', 'online-previous', current - 1, current > 1),
      element('span', 'modn-library__count', `Page ${current}`),
      step('Next page', 'online-next', current + 1, hasMore),
    );
  }

  function showEntries({ entries, total, has_more: hasMore }, asked) {
    thumbnails.reset();
    grid.replaceChildren(...entries.map((entry) => createOnlineTile(entry, ctx, thumbnails)));
    if (entries.length === 0) {
      const empty = element('li', 'modn-card modn-card--empty modn-library__empty');
      empty.dataset.testid = 'online-empty';
      const [title, advice] = asked.page > 1
        ? ['This page has no mods', 'Go back to the previous page.']
        : ['No mods match your search', 'Change the search or clear a category to see other mods.'];
      empty.append(element('h2', undefined, title), element('p', 'modn-muted', advice));
      grid.append(empty);
    }
    count.textContent = total === null
      ? ''
      : `${total.toLocaleString()} ${total === 1 ? 'mod' : 'mods'}`;
    showPager(asked.page, hasMore);
  }

  async function loadCategories() {
    if (hasCategories) {
      return;
    }
    hasCategories = true;
    try {
      const { categories } = await onlineCategories({ gameId: ctx.gameId });
      sidebar.offer(categories);
    } catch {
      hasCategories = false;
    }
  }

  /** @param {import('./online-filters.js').OnlineFilters} wanted */
  async function show(wanted) {
    filters = wanted;
    const token = ++latest;
    const isOld = () => signal?.aborted || token !== latest;
    sidebar.follow(wanted);
    sort.show(wanted.sort, Object.keys(SORT_LABELS));
    status.classList.remove('modn-status--error');
    status.textContent = 'Loading mods…';
    retry.hidden = true;
    grid.setAttribute('aria-busy', 'true');
    try {
      const found = await searchOnline({ gameId: ctx.gameId, ...wanted });
      if (isOld()) {
        return;
      }
      status.textContent = staleText(found.stale_seconds, site);
      retry.hidden = found.stale_seconds === null;
      showEntries(found, wanted);
      void loadCategories();
    } catch (error) {
      if (isOld()) {
        return;
      }
      thumbnails.reset();
      grid.replaceChildren();
      count.textContent = '';
      pager.hidden = true;
      status.textContent = messageFor(error);
      status.classList.add('modn-status--error');
      retry.hidden = false;
    }
    grid.removeAttribute('aria-busy');
  }

  /** Ignores the answer that the page still waits for. */
  function leave() {
    latest += 1;
  }

  /** @param {string} name the name of the site */
  function setSite(name) {
    site = name;
    notice.textContent =
      `These mods come from ${name}. Modn does not review them, and cannot install them yet.`;
  }

  return { element: page, show, leave, setSite, destroy: thumbnails.destroy };
}
