import { element } from './dom.js';
import { writeFilters } from './filters.js';

/** @typedef {'home'|'browse'|'installed'|'collections'} PageId */

const PAGES = [
  { id: 'home', label: 'Home' },
  { id: 'browse', label: 'Browse' },
  { id: 'installed', label: 'Installed' },
  { id: 'collections', label: 'Collections' },
];

let last = { gameId: null, page: 'browse', filters: null };

/**
 * @param {string|undefined} segment the route part after the game ID
 * @returns {PageId|null} null when no page has this name
 */
export function pageFor(segment) {
  if (segment === undefined) {
    return 'home';
  }
  return PAGES.some((page) => page.id === segment && page.id !== 'home') ? segment : null;
}

/**
 * @param {{gameId: string, path: string}} ctx
 * @param {PageId} page
 * @param {import('./filters.js').Filters|null} [filters]
 * @returns {string}
 */
export function pageHref(ctx, page, filters = null) {
  const segment = page === 'home' ? '' : `/${page}`;
  const params = new URLSearchParams();
  if (ctx.path) {
    params.set('path', ctx.path);
  }
  if (filters) {
    writeFilters(filters, params);
  }
  const query = params.size > 0 ? `?${params}` : '';
  return `#/game/${encodeURIComponent(ctx.gameId)}${segment}${query}`;
}

/**
 * The game page that the user saw last, with its filters.
 * @param {{gameId: string, path: string}} ctx
 * @returns {string}
 */
export function lastPageHref(ctx) {
  return last.gameId === ctx.gameId
    ? pageHref(ctx, last.page, last.filters)
    : pageHref(ctx, 'browse');
}

/**
 * The links between the pages of one game, and the heading that names the
 * current page.
 * @param {{gameId: string, path: string}} ctx
 * @param {string} gameName
 * @returns {{element: HTMLElement, heading: HTMLElement,
 *   select: (page: PageId, filters: import('./filters.js').Filters) => void}}
 */
export function createPageNavigation(ctx, gameName) {
  const nav = element('nav', 'modn-library__nav');
  nav.setAttribute('aria-label', `${gameName} pages`);
  const list = element('ul', 'modn-library__nav-list');
  const links = new Map();
  for (const page of PAGES) {
    const link = element('a', 'modn-library__nav-link', page.label);
    link.href = pageHref(ctx, page.id);
    link.dataset.testid = `page-${page.id}`;
    links.set(page.id, link);
    const item = element('li');
    item.append(link);
    list.append(item);
  }
  nav.append(list);
  const heading = element('h2', 'modn-library__page-title');
  heading.dataset.testid = 'page-title';
  heading.tabIndex = -1;

  function select(current, filters) {
    last = { gameId: ctx.gameId, page: current, filters };
    for (const [id, link] of links) {
      link.classList.toggle('modn-library__nav-link--current', id === current);
      if (id === current) {
        link.setAttribute('aria-current', 'page');
      } else {
        link.removeAttribute('aria-current');
      }
    }
    heading.textContent = PAGES.find((page) => page.id === current).label;
  }

  return { element: nav, heading, select };
}
