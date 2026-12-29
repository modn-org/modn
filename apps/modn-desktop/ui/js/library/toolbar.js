import { element } from './dom.js';

const FILTERS = [
  { id: '', label: 'All', testId: 'filter-all' },
  { id: 'installed', label: 'Installed', testId: 'filter-installed' },
  { id: 'not-installed', label: 'Available', testId: 'filter-available' },
  { id: 'update-available', label: 'Updates', testId: 'filter-updates' },
];
const TYPING_PAUSE = 150;

export function createFilterTabs(onSelect) {
  let current = FILTERS[0].id;
  const tabs = element('div', 'modn-tabs');
  tabs.setAttribute('role', 'tablist');
  tabs.setAttribute('aria-label', 'Filter mods');
  const buttons = new Map();
  for (const filter of FILTERS) {
    const tab = element('button', 'modn-tab', filter.label);
    tab.type = 'button';
    tab.setAttribute('role', 'tab');
    tab.dataset.testid = filter.testId;
    tab.id = `library-tab-${filter.testId}`;
    tab.addEventListener('click', () => setFilter(filter.id));
    buttons.set(filter.id, tab);
    tabs.append(tab);
  }
  tabs.addEventListener('keydown', (event) => {
    const index = FILTERS.findIndex((filter) => filter.id === current);
    let next = -1;
    if (event.key === 'ArrowRight') {
      next = (index + 1) % FILTERS.length;
    } else if (event.key === 'ArrowLeft') {
      next = (index - 1 + FILTERS.length) % FILTERS.length;
    } else if (event.key === 'Home') {
      next = 0;
    } else if (event.key === 'End') {
      next = FILTERS.length - 1;
    }
    if (next < 0) {
      return;
    }
    event.preventDefault();
    setFilter(FILTERS[next].id);
    buttons.get(FILTERS[next].id).focus();
  });

  function setFilter(id) {
    show(id);
    onSelect(id);
  }

  function show(id) {
    current = id;
    for (const [filterId, tab] of buttons) {
      const active = filterId === id;
      tab.classList.toggle('modn-tab--active', active);
      tab.setAttribute('aria-selected', active ? 'true' : 'false');
      tab.tabIndex = active ? 0 : -1;
    }
  }

  return { element: tabs, show };
}

export function createSearch(onInput) {
  const field = element('label', 'modn-library__search');
  field.append(element('span', 'modn-library__label', 'Search mods'));
  const input = document.createElement('input');
  input.type = 'search';
  input.className = 'modn-input';
  input.dataset.testid = 'library-search';
  input.setAttribute('aria-label', 'Search mods');
  input.placeholder = 'Search mods';
  let timer = null;
  const stop = () => window.clearTimeout(timer);
  input.addEventListener('input', () => {
    stop();
    timer = window.setTimeout(() => onInput(input.value.trim()), TYPING_PAUSE);
  });
  field.append(input);

  function show(text) {
    if (input.value.trim() !== text) {
      stop();
      input.value = text;
    }
  }

  return { element: field, show, destroy: stop };
}
