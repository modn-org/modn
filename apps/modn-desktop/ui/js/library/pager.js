import { element } from './dom.js';

/**
 * Links to the pages before and after the current one.
 * @param {(page: number) => string} hrefOf
 * @returns {{element: HTMLElement, show: (page: number, pages: number) => void}}
 */
export function createPager(hrefOf) {
  const nav = element('nav', 'modn-library__pager');
  nav.setAttribute('aria-label', 'Pages of mods');
  nav.dataset.testid = 'library-pager';

  function step(label, testId, target, reachable) {
    if (!reachable) {
      return element('span', 'modn-library__pager-step modn-muted', label);
    }
    const link = element('a', 'modn-library__pager-step modn-link', label);
    link.href = hrefOf(target);
    link.dataset.testid = testId;
    return link;
  }

  function show(page, pages) {
    nav.hidden = pages <= 1;
    nav.replaceChildren(
      step('Previous page', 'pager-previous', page - 1, page > 1),
      element('span', 'modn-library__count', `Page ${page} of ${pages}`),
      step('Next page', 'pager-next', page + 1, page < pages),
    );
  }

  return { element: nav, show };
}
