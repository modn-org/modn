import { element } from './dom.js';

/** @typedef {'home'|'browse'|'installed'|'collections'} PageId */

const PAGES = [
  { id: 'home', label: 'Home' },
  { id: 'browse', label: 'Browse' },
  { id: 'installed', label: 'Installed' },
  { id: 'collections', label: 'Collections' },
];

let lastPage = 'browse';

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
 * @param {PageId} [page] the page that the user saw last when omitted
 * @returns {string}
 */
export function pageHref(ctx, page = lastPage) {
  const segment = page === 'home' ? '' : `/${page}`;
  const path = ctx.path ? `?path=${encodeURIComponent(ctx.path)}` : '';
  return `#/game/${encodeURIComponent(ctx.gameId)}${segment}${path}`;
}

/**
 * The links between the pages of one game, and the heading that names the
 * current page.
 * @param {{gameId: string, path: string}} ctx
 * @param {string} gameName
 * @returns {{element: HTMLElement, heading: HTMLElement, select: (page: PageId) => void}}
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

  function select(current) {
    lastPage = current;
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
