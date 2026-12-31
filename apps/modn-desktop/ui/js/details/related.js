import { listCollections } from '../api.js';
import { detailsHref } from '../library/dom.js';
import { collectionHref } from '../library/pages.js';
import { element } from './dom.js';
import { bucketOf } from './model.js';

const SHORT_LIST = 8;

function createList(title, testId) {
  const section = element('section', 'modn-card modn-details__related');
  section.dataset.testid = testId;
  section.hidden = true;
  const heading = element('h2', 'modn-details__heading');
  const list = element('ul', 'modn-details__related-list');
  const all = element('button', 'modn-button modn-button--quiet');
  all.type = 'button';
  section.append(heading, list, all);

  function show(items) {
    const rows = items.map(({ name, href, mark }) => {
      const row = element('li', 'modn-details__related-item');
      const link = element('a', '', name);
      link.href = href;
      row.append(link);
      if (mark) {
        row.append(element('span', 'modn-tag', mark));
      }
      return row;
    });
    heading.textContent = `${title} (${items.length})`;
    list.replaceChildren(...rows.slice(0, SHORT_LIST));
    all.textContent = `Show all ${items.length}`;
    all.hidden = rows.length <= SHORT_LIST;
    all.onclick = () => {
      list.replaceChildren(...rows);
      all.hidden = true;
      rows[SHORT_LIST].children[0].focus();
    };
    section.hidden = items.length === 0;
  }

  return { element: section, show };
}

/**
 * The mods that need this mod, and the collections that contain it. An empty
 * section stays hidden.
 * @param {{gameId: string, modId: string, path: string}} ctx
 * @returns {{elements: HTMLElement[],
 *   show: (model: Object, entries: Object[], packages: Object[]) => Promise<void>}}
 */
export function createRelated(ctx) {
  const requiredBy = createList('Required by', 'required-by');
  const inCollections = createList('In these collections', 'in-collections');

  return {
    elements: [requiredBy.element, inCollections.element],
    async show(model, entries, packages) {
      const bucket = bucketOf(model);
      const owned = new Set(
        packages.filter(({ catalog }) => catalog?.bucket === bucket).map(({ catalog }) => catalog.mod_id),
      );
      const users = entries
        .filter((entry) => entry.bucket === bucket && entry.dependencies?.includes(ctx.modId))
        .map(({ id, name }) => ({
          name,
          href: detailsHref(ctx, id),
          mark: owned.has(id) ? 'Installed' : '',
        }));
      requiredBy.show([
        ...users.filter(({ mark }) => mark),
        ...users.filter(({ mark }) => !mark),
      ]);
      const collections = await listCollections({ gameId: ctx.gameId }).catch(() => []);
      inCollections.show(
        collections
          .filter((item) => item.bucket === bucket && item.mods.includes(ctx.modId))
          .map((item) => ({ name: item.name, href: collectionHref(ctx, bucket, item.id) })),
      );
    },
  };
}
