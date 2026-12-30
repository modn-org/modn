const STEPS = { ArrowDown: 1, ArrowUp: -1 };

/**
 * A menu of commands below a button. The menu opens from the button, moves
 * with the arrow keys, Home and End, and closes on Escape, Tab, a choice or a
 * press outside.
 * @param {{anchor: HTMLButtonElement, container: HTMLElement, id: string,
 *   label: string, testId: string,
 *   listItems: () => {label: string, testId: string, ariaLabel?: string,
 *     onPick: () => void}[]}} options
 * @returns {{close: () => void}}
 */
export function createMenu({ anchor, container, id, label, testId, listItems }) {
  const menu = document.createElement('div');
  menu.className = 'modn-menu';
  menu.id = id;
  menu.dataset.testid = testId;
  menu.setAttribute('role', 'menu');
  menu.setAttribute('aria-label', label);
  menu.hidden = true;
  container.append(menu);

  anchor.setAttribute('aria-haspopup', 'menu');
  anchor.setAttribute('aria-expanded', 'false');
  anchor.setAttribute('aria-controls', id);

  function close() {
    if (menu.hidden) {
      return;
    }
    menu.hidden = true;
    anchor.setAttribute('aria-expanded', 'false');
    document.removeEventListener('pointerdown', onPointerDown, true);
    document.removeEventListener('keydown', onEscape, true);
  }

  function onPointerDown({ target }) {
    if (target instanceof Node && !menu.contains(target) && !anchor.contains(target)) {
      close();
    }
  }

  function onEscape(event) {
    if (event.key === 'Escape') {
      close();
      anchor.focus();
    }
  }

  function itemButton(item) {
    const button = document.createElement('button');
    button.type = 'button';
    button.className = 'modn-menu__item';
    button.textContent = item.label;
    button.dataset.testid = item.testId;
    button.setAttribute('role', 'menuitem');
    if (item.ariaLabel) {
      button.setAttribute('aria-label', item.ariaLabel);
    }
    button.addEventListener('click', () => {
      close();
      anchor.focus();
      item.onPick();
    });
    return button;
  }

  anchor.addEventListener('click', () => {
    if (!menu.hidden) {
      close();
      return;
    }
    menu.replaceChildren(...listItems().map(itemButton));
    menu.hidden = false;
    anchor.setAttribute('aria-expanded', 'true');
    document.addEventListener('pointerdown', onPointerDown, true);
    document.addEventListener('keydown', onEscape, true);
    menu.children[0]?.focus();
  });

  menu.addEventListener('keydown', (event) => {
    if (event.key === 'Tab') {
      close();
      return;
    }
    const items = [...menu.children];
    const index = items.indexOf(document.activeElement);
    let next;
    if (event.key === 'Home') {
      next = 0;
    } else if (event.key === 'End') {
      next = items.length - 1;
    } else if (Object.hasOwn(STEPS, event.key)) {
      next = (index + STEPS[event.key] + items.length) % items.length;
    } else {
      return;
    }
    event.preventDefault();
    items[next]?.focus();
  });

  return { close };
}
