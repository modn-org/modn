import { openLink } from '../api.js';
import { noFilters } from '../library/filters.js';
import { pageHref } from '../library/pages.js';
import { messageFor } from '../messages.js';
import { showToast } from '../toast.js';
import { element } from './dom.js';
import { bucketOf, sourceOf, versionOf } from './model.js';

function strings(value) {
  return Array.isArray(value) ? value.filter((item) => typeof item === 'string') : [];
}

/**
 * @param {string} day such as `2026-12-30`
 * @returns {HTMLElement}
 */
export function dateNode(day) {
  const node = element('time', '', new Date(`${day}T00:00:00`).toLocaleDateString());
  node.dateTime = day;
  return node;
}

function tagNodes(tags, ctx) {
  return tags.map((tag) => {
    const link = element('a', 'modn-tag', tag);
    link.href = pageHref(ctx, 'browse', { ...noFilters(), tags: [tag] });
    link.setAttribute('aria-label', `Browse mods with the tag ${tag}`);
    return link;
  });
}

function homepageNode(url) {
  const open = element('button', 'modn-link modn-details__homepage', url);
  open.type = 'button';
  open.dataset.testid = 'details-homepage';
  open.setAttribute('aria-label', `Open the homepage ${url} in your browser`);
  open.addEventListener('click', () => {
    const address = URL.canParse(url) ? new URL(url).href : url;
    openLink({ url: address }).catch((error) => showToast(messageFor(error)));
  });
  return open;
}

/**
 * A card with one row for each fact that has a value.
 * @returns {{element: HTMLElement,
 *   show: (facts: [string, string|Node|Node[]|null|undefined|false][]) => void}}
 */
export function createFactCard() {
  const aside = element('aside', 'modn-card modn-details__facts');
  aside.setAttribute('aria-label', 'Facts');
  const heading = element('h2', 'modn-details__heading', 'About this mod');
  aside.hidden = true;
  const list = element('dl', 'modn-details__meta');
  list.dataset.testid = 'details-meta';
  aside.append(heading, list);

  function show(offered) {
    const facts = offered.filter(([, value]) => (Array.isArray(value) ? value.length > 0 : value));
    list.replaceChildren(
      ...facts.map(([name, value]) => {
        const row = element('div', 'modn-details__fact');
        const detail = element('dd');
        if (typeof value === 'string') {
          detail.textContent = value;
        } else {
          detail.append(...[value].flat());
        }
        row.append(element('dt', '', name), detail);
        return row;
      }),
    );
    aside.hidden = facts.length === 0;
  }

  return { element: aside, show };
}

/**
 * The facts sidebar: one row for each fact that Modn knows about the mod.
 * @param {{gameId: string, path: string}} ctx
 * @returns {{element: HTMLElement,
 *   show: (model: ReturnType<typeof import('./model.js').modelOf>) => void}}
 */
export function createFacts(ctx) {
  const card = createFactCard();

  function show(model) {
    const entry = model.entry || {};
    const authors = strings(entry.authors);
    card.show([
      [authors.length > 1 ? 'Authors' : 'Author', authors.join(', ')],
      ['Version', versionOf(model)],
      ['Bucket', bucketOf(model)],
      ['Source', sourceOf(model)],
      ['Released', entry.released_on && dateNode(entry.released_on)],
      ['Tags', tagNodes(strings(entry.tags), ctx)],
      ['Homepage', entry.homepage && homepageNode(entry.homepage)],
    ]);
  }

  return { element: card.element, show };
}
