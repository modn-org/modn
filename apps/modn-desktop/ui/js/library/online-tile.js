import { element, initials } from './dom.js';
import { onlineHref } from './pages.js';

/**
 * @param {import('../api/online.js').OnlineEntry} entry
 * @returns {string[]} the counts and the date that the site gives
 */
export function onlineFacts({ downloads, rating, updated_on: day }) {
  const facts = [];
  if (downloads !== null) {
    facts.push(`${downloads.toLocaleString()} ${downloads === 1 ? 'download' : 'downloads'}`);
  }
  if (rating !== null) {
    facts.push(`Rating ${rating.toLocaleString()}`);
  }
  if (day) {
    facts.push(`Updated ${new Date(`${day}T00:00:00`).toLocaleDateString()}`);
  }
  return facts;
}

/**
 * @param {import('../api/online.js').OnlineEntry} entry
 * @returns {HTMLElement[]} marks for a mod that needs care
 */
export function onlineMarks({ deprecated, adult, catalog }) {
  const marks = [];
  if (deprecated) {
    marks.push(element('span', 'modn-tag modn-tile__warning', 'Deprecated'));
  }
  if (adult) {
    marks.push(element('span', 'modn-tag modn-tile__warning', 'Adult content'));
  }
  if (catalog) {
    marks.push(element('span', 'modn-tag', `Also in ${catalog.bucket}`));
  }
  return marks;
}

/**
 * @param {import('../api/online.js').OnlineEntry} entry
 * @param {{gameId: string, path: string}} ctx
 * @param {{watch: (model: Object, art: HTMLElement) => void}} thumbnails
 * @returns {HTMLLIElement}
 */
export function createOnlineTile(entry, ctx, thumbnails) {
  const tile = element('li', 'modn-card modn-tile');
  tile.dataset.testid = `online-tile-${entry.package}`;
  const art = element('div', 'modn-tile__art');
  art.setAttribute('aria-hidden', 'true');
  art.append(element('span', 'modn-tile__initials', initials(entry.name)));
  thumbnails.watch(entry, art);

  const body = element('div', 'modn-tile__body');
  const name = element('a', 'modn-tile__name', entry.name);
  name.href = onlineHref(ctx, entry.package);
  name.dataset.testid = 'online-tile-details';
  name.setAttribute('aria-label', `Open details for ${entry.name}`);
  body.append(name, element('p', 'modn-muted', `By ${entry.author}`));
  const tags = element('div', 'modn-tile__tags');
  tags.append(
    ...onlineMarks(entry),
    ...entry.categories.slice(0, 3).map((category) => element('span', 'modn-tag', category)),
  );
  if (tags.childElementCount > 0) {
    body.append(tags);
  }
  body.append(element('p', 'modn-tile__state', onlineFacts(entry).join(' · ')));
  tile.append(art, body);
  return tile;
}
