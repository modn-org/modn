import { element } from './dom.js';
import { createFilterTabs, createSearch } from './toolbar.js';

const SORT_LABELS = {
  name: 'Name',
  featured: 'Featured',
  updated: 'Last updated',
  new: 'Newest in the catalog',
  required: 'Most required',
};

/**
 * @param {(sort: string) => void} onChange
 * @param {Object<string, string>} [labels] the text of each order
 * @param {string} [testId]
 */
export function createSortPicker(onChange, labels = SORT_LABELS, testId = 'library-sort') {
  const field = element('label', 'modn-library__picker');
  field.append(element('span', 'modn-library__label', 'Sort by'));
  const select = element('select', 'modn-select');
  select.dataset.testid = testId;
  select.setAttribute('aria-label', 'Sort by');
  select.addEventListener('change', () => onChange(select.value));
  field.append(select);

  function show(sort, sorts) {
    const offered = sorts.includes(sort) ? sorts : [...sorts, sort];
    select.replaceChildren(
      ...offered.map((name) => {
        const option = element('option', undefined, labels[name] || name);
        option.value = name;
        return option;
      }),
    );
    select.value = sort;
    field.hidden = offered.length < 2;
  }

  return { element: field, show };
}

function createTagList(onChange) {
  const group = element('fieldset', 'modn-library__tags');
  group.dataset.testid = 'library-tags';
  const list = element('ul', 'modn-library__tag-list');
  group.append(element('legend', 'modn-library__label', 'Tags'), list);
  const boxes = new Map();

  function boxFor(name) {
    const kept = boxes.get(name);
    if (kept) {
      return kept;
    }
    const item = element('li');
    const label = element('label', 'modn-library__tag');
    const input = element('input');
    input.type = 'checkbox';
    input.dataset.testid = `tag-${name}`;
    input.addEventListener('change', () => {
      onChange([...boxes].filter(([, box]) => box.input.checked).map(([tag]) => tag));
    });
    const count = element('span', 'modn-library__tag-count');
    label.append(input, element('span', undefined, name), count);
    item.append(label);
    const box = { item, input, count };
    boxes.set(name, box);
    return box;
  }

  function show(selected, tags) {
    const counts = new Map(tags.map((tag) => [tag.name, tag.count]));
    for (const name of selected) {
      if (!counts.has(name)) {
        counts.set(name, 0);
      }
    }
    for (const name of [...boxes.keys()]) {
      if (!counts.has(name)) {
        boxes.delete(name);
      }
    }
    const held = [...boxes.values()].find((box) => box.input === document.activeElement);
    const heldTop = () => held?.item.offsetTop ?? 0;
    const top = list.scrollTop - heldTop();
    const names = [...counts.keys()].sort((left, right) => left.localeCompare(right));
    list.replaceChildren(
      ...names.map((name) => {
        const box = boxFor(name);
        box.input.checked = selected.includes(name);
        box.count.textContent = ` ${counts.get(name)}`;
        return box.item;
      }),
    );
    list.scrollTop = top + heldTop();
    held?.input.focus({ preventScroll: true });
    group.hidden = names.length === 0;
  }

  return { element: group, show };
}

/**
 * The search, state and tag filters beside the list of mods, and the order
 * picker above it.
 * @param {(change: Partial<import('./filters.js').Filters>, typing: boolean) => void} onChange
 *   `typing` is true while the user writes in the search field
 */
export function createSidebar(onChange) {
  const search = createSearch((typed) => onChange(typed, true));
  const choose = (change) => onChange({ ...search.take(), ...change }, false);
  const states = createFilterTabs((state) => choose({ state }));
  const sort = createSortPicker((value) => choose({ sort: value }));
  const tags = createTagList((value) => choose({ tags: value }));
  const aside = element('search', 'modn-library__sidebar');
  aside.setAttribute('aria-label', 'Filter mods');
  aside.append(search.element, states.element, tags.element);

  let offered = { sorts: [], tags: [] };

  /**
   * Marks the filters of a new route.
   * @param {import('./filters.js').Filters} filters
   * @param {boolean} withStates
   */
  function follow(filters, withStates) {
    search.show(filters.text);
    states.element.hidden = !withStates;
    states.show(filters.state);
    sort.show(filters.sort, offered.sorts);
    tags.show(filters.tags, offered.tags);
  }

  /**
   * Offers the orders and tags of an answer. The search field stays as it is,
   * because the user can already type the next text.
   * @param {import('./filters.js').Filters} filters
   * @param {import('./data.js').LibraryPage} result
   */
  function offer(filters, result) {
    offered = result;
    sort.show(filters.sort, result.sorts);
    tags.show(filters.tags, result.tags);
  }

  return {
    element: aside,
    sort: sort.element,
    follow,
    offer,
    stopTyping: search.destroy,
    destroy: search.destroy,
  };
}
