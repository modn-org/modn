import { element } from './dom.js';
import { createTile } from './tile.js';

function emptyTitle(filter, query) {
  if (query) {
    return 'No mods match your search';
  }
  if (filter === 'installed') {
    return 'No installed mods';
  }
  if (filter === 'available') {
    return 'Everything is installed';
  }
  return 'No mods found';
}

function emptyText(filter) {
  if (filter === 'installed') {
    return 'Install a mod from Browse, or install a local archive from Installed.';
  }
  if (filter === 'available') {
    return 'Switch the filter to see other mods in this installation.';
  }
  return 'The selected bucket lists no mods for this game.';
}

export function createModGrid(ctx, tileOptions) {
  const grid = element('ul', 'modn-grid modn-library__grid');
  grid.dataset.testid = 'library-grid';
  grid.setAttribute('aria-label', 'Mods');

  function show(models, { filter, query }) {
    grid.replaceChildren();
    tileOptions.thumbnails.reset();
    if (models.length === 0) {
      const empty = element('li', 'modn-card modn-card--empty modn-library__empty');
      empty.dataset.testid = 'library-empty';
      empty.append(element('h2', undefined, emptyTitle(filter, query)));
      empty.append(element('p', 'modn-muted', emptyText(filter)));
      grid.append(empty);
      return;
    }
    for (const model of models) {
      grid.append(createTile(model, ctx, tileOptions));
    }
  }

  return { element: grid, show };
}
