import { detailsHref } from '../library/dom.js';
import { element } from './dom.js';

function stateOf(release, installed) {
  if (installed) {
    return installed.version ? `Installed ${installed.version}` : 'Installed';
  }
  return release ? 'Not installed' : 'Not in this bucket';
}

/**
 * The mods that this mod needs, with the version rule and the state of each.
 * @param {{gameId: string, path: string}} ctx
 * @returns {{element: HTMLElement,
 *   show: (model: Object, entries: Object[], packages: Object[]) => number}}
 */
export function createRequirements(ctx) {
  const panel = element('div', 'modn-details__panel');
  const note = element('p', 'modn-muted');
  note.dataset.testid = 'requirements-note';
  const list = element('ul', 'modn-details__requirements');
  list.setAttribute('aria-label', 'Required mods');
  panel.append(note, list);

  function rowOf(id, entry, entries, packages) {
    const release = entries.find((item) => item.bucket === entry.bucket && item.id === id);
    const installed = packages.find(
      ({ catalog }) => catalog?.bucket === entry.bucket && catalog.mod_id === id,
    );
    const row = element('li', 'modn-row');
    const text = element('div', 'modn-row__text');
    const name = element(release || installed ? 'a' : 'span', '', release?.name || id);
    if (release || installed) {
      name.href = detailsHref(ctx, id);
    }
    const rule = entry.dependency_versions?.[id];
    text.append(name, element('p', 'modn-muted', rule ? `Version ${rule}` : 'Any version'));
    row.append(text, element('span', 'modn-tag', stateOf(release, installed)));
    return row;
  }

  return {
    element: panel,
    show({ entry }, entries, packages) {
      const needed = entry?.dependencies || [];
      list.replaceChildren(...needed.map((id) => rowOf(id, entry, entries, packages)));
      if (!entry) {
        note.textContent = 'Modn does not know the requirements of this mod.';
      } else if (needed.length === 0) {
        note.textContent = 'This mod needs no other mod.';
      } else {
        note.textContent = 'Install also installs the required mods.';
      }
      return needed.length;
    },
  };
}
