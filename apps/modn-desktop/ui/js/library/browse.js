import { element } from './dom.js';

function picker(labelText, testId) {
  const field = element('label', 'modn-library__picker');
  field.append(element('span', 'modn-library__label', labelText));
  const select = document.createElement('select');
  select.className = 'modn-select';
  select.dataset.testid = testId;
  select.setAttribute('aria-label', labelText);
  field.append(select);
  return { field, select };
}

function setOptions(select, options, value) {
  select.replaceChildren();
  for (const entry of options) {
    const option = document.createElement('option');
    option.value = entry.value;
    option.textContent = entry.label;
    option.selected = entry.value === value;
    select.append(option);
  }
  select.value = value;
}

/**
 * The view and tag pickers of the catalog browser. The Featured view
 * appears only when `main` publishes a `featured` collection for the game.
 * @param {() => void} onChange runs after the user picks a view or a tag
 * @returns {{
 *   element: HTMLElement,
 *   state: {view: 'featured'|'name', tag: string, featured: string[]},
 *   setFeatured: (ids: string[]) => void,
 *   setTags: (tags: string[]) => void,
 * }}
 */
export function createBrowseControls(onChange) {
  const state = { view: 'name', tag: '', featured: [] };
  const wrapper = element('div', 'modn-actions');
  const view = picker('View', 'library-view');
  const tag = picker('Tag', 'library-tag');
  wrapper.append(view.field, tag.field);
  view.select.addEventListener('change', () => {
    state.view = view.select.value === 'featured' ? 'featured' : 'name';
    onChange();
  });
  tag.select.addEventListener('change', () => {
    state.tag = tag.select.value;
    onChange();
  });

  function renderViews() {
    const options = [{ value: 'name', label: 'Name' }];
    let fellBack = false;
    if (state.featured.length > 0) {
      options.unshift({ value: 'featured', label: 'Featured' });
    } else if (state.view === 'featured') {
      state.view = 'name';
      fellBack = true;
    }
    setOptions(view.select, options, state.view);
    if (fellBack) {
      onChange();
    }
  }

  function setFeatured(ids) {
    state.featured = ids;
    renderViews();
  }

  function setTags(tags) {
    if (state.tag && !tags.includes(state.tag)) {
      state.tag = '';
    }
    setOptions(
      tag.select,
      [{ value: '', label: 'All tags' }, ...tags.map((name) => ({ value: name, label: name }))],
      state.tag,
    );
    tag.field.hidden = tags.length === 0;
  }

  renderViews();
  setTags([]);
  return { element: wrapper, state, setFeatured, setTags };
}
