import { element } from './dom.js';
import { CATEGORY_LIMIT } from './online-filters.js';

function checkbox(label, testId, onChange) {
  const field = element('label', 'modn-library__tag');
  const input = element('input');
  input.type = 'checkbox';
  input.dataset.testid = testId;
  input.addEventListener('change', onChange);
  field.append(input, element('span', undefined, label));
  return { field, input };
}

/**
 * The search and the filters of the online mod site. The text goes to the
 * site only when the user submits it, or changes a filter or the order.
 * @param {(change: Partial<import('./online-filters.js').OnlineFilters>) => void} onChange
 */
export function createOnlineSidebar(onChange) {
  const aside = element('search', 'modn-library__sidebar');
  aside.setAttribute('aria-label', 'Filter online mods');

  const form = element('form', 'modn-library__search');
  const field = element('label', 'modn-library__search');
  const input = element('input', 'modn-input');
  input.type = 'search';
  input.maxLength = 200;
  input.dataset.testid = 'online-search';
  field.append(element('span', 'modn-library__label', 'Search mods'), input);
  const submit = element('button', 'modn-button modn-button--secondary', 'Search');
  submit.type = 'submit';
  submit.dataset.testid = 'online-search-submit';
  form.append(field, submit);
  const typed = () => ({ text: input.value.trim() });
  form.addEventListener('submit', (event) => {
    event.preventDefault();
    onChange(typed());
  });

  const group = element('fieldset', 'modn-library__tags');
  group.dataset.testid = 'online-categories';
  group.hidden = true;
  const list = element('ul', 'modn-library__tag-list');
  const full = element('p', 'modn-muted', `You can choose ${CATEGORY_LIMIT} categories at most.`);
  full.setAttribute('role', 'status');
  full.dataset.testid = 'online-categories-full';
  full.hidden = true;
  group.append(element('legend', 'modn-library__label', 'Categories'), full, list);
  let boxes = new Map();
  let selected = [];

  const more = element('fieldset', 'modn-library__tags');
  const flags = {
    deprecated: checkbox('Deprecated mods', 'online-deprecated', () =>
      onChange({ ...typed(), deprecated: flags.deprecated.input.checked })),
    adult: checkbox('Adult content', 'online-adult', () =>
      onChange({ ...typed(), adult: flags.adult.input.checked })),
  };
  more.append(
    element('legend', 'modn-library__label', 'Also show'),
    flags.deprecated.field,
    flags.adult.field,
  );
  aside.append(form, group, more);

  function markCategories() {
    full.hidden = selected.length < CATEGORY_LIMIT;
    for (const [id, box] of boxes) {
      box.input.checked = selected.includes(id);
      box.input.disabled = !full.hidden && !box.input.checked;
    }
  }

  /** @param {{id: string, name: string}[]} categories */
  function offer(categories) {
    const choose = () =>
      onChange({
        ...typed(),
        categories: [...boxes].filter(([, box]) => box.input.checked).map(([id]) => id),
      });
    boxes = new Map(
      categories.map(({ id, name }) => [id, checkbox(name, `online-category-${id}`, choose)]),
    );
    list.replaceChildren(
      ...[...boxes.values()].map((box) => {
        const item = element('li');
        item.append(box.field);
        return item;
      }),
    );
    group.hidden = boxes.size === 0;
    markCategories();
  }

  /** @param {import('./online-filters.js').OnlineFilters} filters */
  function follow(filters) {
    input.value = filters.text;
    selected = filters.categories;
    markCategories();
    flags.deprecated.input.checked = filters.deprecated;
    flags.adult.input.checked = filters.adult;
  }

  return { element: aside, typed, offer, follow };
}
