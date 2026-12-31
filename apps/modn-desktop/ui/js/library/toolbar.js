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

/**
 * The search field. It reports the text after a pause in typing.
 * @param {(change: {text?: string}) => void} onInput
 * @returns {{element: HTMLElement, show: (text: string) => void,
 *   take: () => {text?: string}, destroy: () => void}} `take` gives the text
 *   that still waits for the pause, and ends the wait
 */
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
  const stop = () => {
    window.clearTimeout(timer);
    timer = null;
  };
  input.addEventListener('input', () => {
    stop();
    timer = window.setTimeout(() => onInput(take()), TYPING_PAUSE);
  });
  field.append(input);

  function show(text) {
    stop();
    if (input.value.trim() !== text) {
      input.value = text;
    }
  }

  function take() {
    const typed = timer === null ? {} : { text: input.value.trim() };
    stop();
    return typed;
  }

  return { element: field, show, take, destroy: stop };
}
