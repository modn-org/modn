import { element } from './dom.js';
import { writeFilters } from './filters.js';
import { writeOnlineFilters } from './online-filters.js';

/**
 * @typedef {'home'|'browse'|'online'|'installed'|'collections'|'profiles'} PageId
 * @typedef {import('./filters.js').Filters|import('./online-filters.js').OnlineFilters} PageFilters
 *   the online page has filters of its own
 */

const PAGES = [
  { id: 'home', label: 'Home' },
  { id: 'browse', label: 'Browse' },
  { id: 'online', label: 'Online' },
  { id: 'installed', label: 'Installed' },
  { id: 'collections', label: 'Collections' },
  { id: 'profiles', label: 'Profiles' },
];

let last = { gameId: null, path: '', href: '' };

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
 * @param {PageFilters|null} [filters]
 * @returns {string}
 */
export function pageHref(ctx, page, filters = null) {
  const segment = page === 'home' ? '' : `/${page}`;
  const params = new URLSearchParams();
  if (ctx.path) {
    params.set('path', ctx.path);
  }
  if (filters) {
    const write = page === 'online' ? writeOnlineFilters : writeFilters;
    write(filters, params);
  }
  const query = params.size > 0 ? `?${params}` : '';
  return `#/game/${encodeURIComponent(ctx.gameId)}${segment}${query}`;
}

/**
 * @param {{gameId: string, path: string}} ctx
 * @param {string} bucket
 * @param {string} id
 * @returns {string}
 */
export function collectionHref(ctx, bucket, id) {
  const [base, query = ''] = pageHref(ctx, 'collections').split('?');
  const route = `${base}/${encodeURIComponent(bucket)}/${encodeURIComponent(id)}`;
  return query ? `${route}?${query}` : route;
}

/**
 * @param {{gameId: string, path: string}} ctx
 * @param {string} name the package name on its site, such as `team/mod`
 * @returns {string}
 */
export function onlineHref(ctx, name) {
  const [base, query = ''] = pageHref(ctx, 'online').split('?');
  const route = `${base}/${name.split('/').map(encodeURIComponent).join('/')}`;
  return query ? `${route}?${query}` : route;
}

/**
 * Names the page that a mod page leads back to.
 * @param {{gameId: string, path: string}} ctx
 * @param {string} href
 */
export function rememberPage({ gameId, path }, href) {
  last = { gameId, path, href };
}

/**
 * The page of this installation that the user saw last, with its filters.
 * @param {{gameId: string, path: string}} ctx
 * @returns {string}
 */
export function lastPageHref(ctx) {
  return last.gameId === ctx.gameId && last.path === ctx.path
    ? last.href
    : pageHref(ctx, 'browse');
}

/**
 * The links between the pages of one game, and the heading that names the
 * current page.
 * @param {{gameId: string, path: string}} ctx
 * @param {string} gameName
 * @returns {{element: HTMLElement, heading: HTMLElement,
 *   select: (page: PageId, filters: PageFilters) => void,
 *   offerOnline: (name: string) => void}} `offerOnline` shows the link to the
 *   online mod site of the game, with the name of the site
 */
export function createPageNavigation(ctx, gameName) {
  const nav = element('nav', 'modn-library__nav');
  nav.setAttribute('aria-label', `${gameName} pages`);
  const list = element('ul', 'modn-library__nav-list');
  const links = new Map();
  let current = 'home';
  for (const page of PAGES) {
    const link = element('a', 'modn-library__nav-link', page.label);
    link.href = pageHref(ctx, page.id);
    link.dataset.testid = `page-${page.id}`;
    links.set(page.id, link);
    const item = element('li');
    item.append(link);
    list.append(item);
  }
  links.get('online').hidden = true;
  nav.append(list);
  const heading = element('h2', 'modn-library__page-title');
  heading.dataset.testid = 'page-title';
  heading.tabIndex = -1;

  function select(next, filters) {
    current = next;
    rememberPage(ctx, pageHref(ctx, current, filters));
    for (const [id, link] of links) {
      link.classList.toggle('modn-library__nav-link--current', id === current);
      if (id === current) {
        link.setAttribute('aria-current', 'page');
      } else {
        link.removeAttribute('aria-current');
      }
    }
    heading.textContent = links.get(current).textContent;
  }

  function offerOnline(name) {
    const link = links.get('online');
    link.textContent = name;
    link.hidden = false;
    if (current === 'online') {
      heading.textContent = name;
    }
  }

  return { element: nav, heading, select, offerOnline };
}
