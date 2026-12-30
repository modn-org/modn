import { element } from './dom.js';

/**
 * Tabs for the parts of one page. The arrow keys, Home and End move the focus;
 * Enter, Space or a click shows the part, because a part can start a slow read.
 * @param {{label: string, selected: string,
 *   tabs: {id: string, label: string, panel: HTMLElement}[],
 *   onSelect: (id: string) => void}} options
 * @returns {{element: HTMLElement, rename: (id: string, label: string) => void}}
 */
export function createTabs({ label, tabs, selected, onSelect }) {
  const view = element('div', 'modn-details__sections');
  const list = element('div', 'modn-details__tabs');
  list.setAttribute('role', 'tablist');
  list.setAttribute('aria-label', label);
  view.append(list);

  const parts = tabs.map((tab) => {
    const button = element('button', 'modn-details__tab', tab.label);
    button.type = 'button';
    button.id = `modn-tab-${tab.id}`;
    button.dataset.testid = `tab-${tab.id}`;
    button.setAttribute('role', 'tab');
    button.setAttribute('aria-controls', `modn-panel-${tab.id}`);
    button.addEventListener('click', () => {
      mark(tab.id);
      onSelect(tab.id);
    });
    tab.panel.id = `modn-panel-${tab.id}`;
    tab.panel.setAttribute('role', 'tabpanel');
    tab.panel.setAttribute('aria-labelledby', button.id);
    tab.panel.tabIndex = 0;
    list.append(button);
    view.append(tab.panel);
    return { ...tab, button };
  });

  function mark(id) {
    for (const part of parts) {
      const current = part.id === id;
      part.button.setAttribute('aria-selected', String(current));
      part.button.tabIndex = current ? 0 : -1;
      part.panel.hidden = !current;
    }
  }

  list.addEventListener('keydown', (event) => {
    if (event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) {
      return;
    }
    const last = parts.length - 1;
    const index = parts.findIndex(({ button }) => button === document.activeElement);
    const next = {
      ArrowRight: index === last ? 0 : index + 1,
      ArrowLeft: index <= 0 ? last : index - 1,
      Home: 0,
      End: last,
    }[event.key];
    if (next !== undefined) {
      event.preventDefault();
      parts[next].button.focus();
    }
  });

  mark(selected);
  return {
    element: view,
    rename(id, text) {
      parts.find((part) => part.id === id).button.textContent = text;
    },
  };
}
