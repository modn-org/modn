import { element } from './dom.js';
import { createTile } from './tile.js';

function emptyTitle({ text, tags, state }) {
  if (text || tags.length > 0) {
    return 'No mods match your search';
  }
  return {
    installed: 'No installed mods',
    'not-installed': 'Everything is installed',
    'update-available': 'Every mod is up to date',
  }[state] || 'No mods found';
}

function emptyText({ text, tags, state }) {
  if (text || tags.length > 0) {
    return 'Change the search or clear a tag to see other mods.';
  }
  if (state === 'installed') {
    return 'Install a mod from Browse, or install a local archive from Installed.';
  }
  if (state) {
    return 'Switch the filter to see other mods in this installation.';
  }
  return 'The selected bucket lists no mods for this game.';
}

export function createModGrid(ctx, tileOptions) {
  const grid = element('ul', 'modn-grid modn-library__grid');
  grid.dataset.testid = 'library-grid';
  grid.setAttribute('aria-label', 'Mods');

  function clear() {
    grid.replaceChildren();
    tileOptions.thumbnails.reset();
  }

  function show(models, filters) {
    clear();
    if (models.length === 0) {
      const empty = element('li', 'modn-card modn-card--empty modn-library__empty');
      empty.dataset.testid = 'library-empty';
      empty.append(element('h2', undefined, emptyTitle(filters)));
      empty.append(element('p', 'modn-muted', emptyText(filters)));
      grid.append(empty);
      return;
    }
    for (const model of models) {
      grid.append(createTile(model, ctx, tileOptions));
    }
  }

  return { element: grid, clear, show };
}
