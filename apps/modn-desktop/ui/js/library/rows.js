import { element, detailsHref, initials } from './dom.js';
import { noFilters } from './filters.js';
import { pageHref } from './pages.js';
import { createThumbnails } from './thumbnails.js';

const ROWS = [
  { sort: 'featured', title: 'Featured', belongs: (model) => model.featured },
  { sort: 'updated', title: 'Recently updated', belongs: (model) => model.releasedOn !== '' },
  { sort: 'required', title: 'Most required by other mods', belongs: (model) => model.requiredBy > 0 },
];

function noteFor(model) {
  if (model.installedPackage) {
    return model.hasUpdate ? 'Update available' : 'Installed';
  }
  return model.authors.length > 0 ? `By ${model.authors.join(', ')}` : '';
}

function pageWidth(track) {
  const [first, second] = track.children;
  if (!second) {
    return track.clientWidth;
  }
  const step = second.offsetLeft - first.offsetLeft;
  const gap = step - first.offsetWidth;
  return Math.max(1, Math.floor((track.clientWidth + gap) / step)) * step;
}

function createCard(model, ctx, thumbnails) {
  const item = element('li', 'modn-row-card');
  const link = element('a', 'modn-row-card__link');
  link.href = detailsHref(ctx, model.modId);
  link.dataset.testid = `row-mod-${model.modId}`;
  const art = element('div', 'modn-tile__art modn-row-card__art');
  art.setAttribute('aria-hidden', 'true');
  art.append(element('span', 'modn-tile__initials', initials(model.name)));
  thumbnails.watch(model, art);
  link.append(art, element('span', 'modn-row-card__name', model.name));
  item.append(link, element('p', 'modn-row-card__note', noteFor(model)));
  return item;
}

function createRow({ sort, title, belongs }, ctx) {
  const section = element('section', 'modn-library__row');
  section.dataset.testid = `row-${sort}`;
  section.setAttribute('aria-label', title);
  const track = element('ul', 'modn-library__row-track');
  const thumbnails = createThumbnails(ctx);

  function arrow(label, text, direction) {
    const button = element('button', 'modn-button modn-button--quiet modn-library__row-arrow', text);
    button.type = 'button';
    button.setAttribute('aria-label', `${label}: ${title}`);
    button.dataset.testid = `row-${sort}-${direction < 0 ? 'back' : 'on'}`;
    button.addEventListener('click', () => track.scrollBy({ left: direction * pageWidth(track) }));
    return button;
  }

  const back = arrow('Earlier mods', '‹', -1);
  const on = arrow('More mods', '›', 1);
  const all = element('a', 'modn-link', 'View all');
  all.href = pageHref(ctx, 'browse', { ...noFilters(), sort });
  all.setAttribute('aria-label', `View all: ${title}`);
  all.dataset.testid = `row-${sort}-all`;
  const head = element('div', 'modn-library__row-head');
  head.append(element('h3', 'modn-library__row-title', title), all, back, on);
  section.append(head, track);

  function syncArrows() {
    const last = track.scrollWidth - track.clientWidth;
    const focused = document.activeElement;
    back.hidden = last <= 1;
    on.hidden = last <= 1;
    back.disabled = track.scrollLeft <= 1;
    on.disabled = track.scrollLeft >= last - 1;
    if (focused === back && back.disabled) {
      on.focus();
    } else if (focused === on && on.disabled) {
      back.focus();
    }
  }

  let listed = null;
  const resize = new ResizeObserver(syncArrows);
  resize.observe(track);
  track.addEventListener('scrollend', syncArrows);

  function show(models) {
    if (models === listed) {
      return;
    }
    listed = models;
    const shown = models.filter(belongs);
    section.hidden = shown.length === 0;
    const links = () => [...track.querySelectorAll('.modn-row-card__link')];
    const focused = links().find((link) => link === document.activeElement);
    thumbnails.reset();
    track.replaceChildren(...shown.map((model) => createCard(model, ctx, thumbnails)));
    if (focused) {
      const same = links().find((link) => link.href === focused.href);
      (same ?? all).focus({ preventScroll: true });
    }
    syncArrows();
  }

  show([]);
  return {
    element: section,
    sort,
    show,
    destroy() {
      resize.disconnect();
      thumbnails.destroy();
    },
  };
}

/**
 * The rows of mods on the Home page of a game. A row without data stays
 * hidden.
 * @param {{gameId: string, path: string}} ctx
 * @param {ReturnType<typeof import('./source.js').createModSource>} source
 */
export function createHomeRows(ctx, source) {
  const view = element('div', 'modn-library__rows');
  const rows = ROWS.map((row) => createRow(row, ctx));
  view.append(...rows.map((row) => row.element));
  let turn = 0;

  /** @param {string[]} sorts the orders that the catalog has data for */
  async function show(sorts) {
    const current = ++turn;
    await Promise.all(
      rows.map(async (row) => {
        const models = sorts.includes(row.sort) ? await source.first(row.sort).catch(() => []) : [];
        if (current === turn) {
          row.show(models);
        }
      }),
    );
  }

  return {
    element: view,
    show,
    destroy() {
      turn += 1;
      rows.forEach((row) => row.destroy());
    },
  };
}
