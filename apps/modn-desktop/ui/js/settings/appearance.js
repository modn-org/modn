import { setAppearance } from '../api.js';
import { appearanceMode, applyAppearance, onAppearanceChange } from '../appearance.js';
import { element } from '../home/dom.js';
import { messageFor } from '../messages.js';

const CHOICES = [
  ['system', 'System'],
  ['light', 'Light'],
  ['dark', 'Dark'],
];

/**
 * Appearance section: System / Light / Dark radio group synced with the Theme panel.
 * @param {{set?: typeof setAppearance}} [api]
 * @returns {HTMLElement}
 */
export function createAppearanceSection(api = {}) {
  const saveAppearance = api.set ?? setAppearance;

  const card = element('section', 'modn-card modn-settings__section');
  card.dataset.testid = 'settings-appearance';
  card.setAttribute('aria-label', 'Appearance');

  const fieldset = element('fieldset', 'modn-settings__fieldset');
  const legend = element('legend', 'modn-settings__legend', 'Appearance');
  const row = element('div', 'modn-settings__choices');

  const note = element('p', 'modn-muted', '');
  note.dataset.testid = 'settings-appearance-note';
  note.setAttribute('role', 'status');

  const inputs = new Map();
  let current = appearanceMode();
  let pending = false;

  function syncRadios(mode) {
    current = mode;
    for (const [value, input] of inputs) {
      input.checked = value === mode;
      input.disabled = pending;
    }
  }

  for (const [value, labelText] of CHOICES) {
    const id = `settings-appearance-${value}`;
    const label = element('label', 'modn-settings__choice');
    label.setAttribute('for', id);
    const input = document.createElement('input');
    input.type = 'radio';
    input.id = id;
    input.name = 'modn-appearance';
    input.value = value;
    input.dataset.testid = `settings-appearance-${value}`;
    input.checked = value === current;
    input.addEventListener('change', async () => {
      if (!input.checked || pending || value === current) {
        return;
      }
      const previous = current;
      pending = true;
      note.textContent = '';
      syncRadios(value);
      try {
        await saveAppearance(value);
        applyAppearance(value);
        current = value;
      } catch (error) {
        current = previous;
        note.textContent = messageFor(error);
      } finally {
        pending = false;
        syncRadios(current);
      }
    });
    label.append(input, element('span', undefined, labelText));
    row.append(label);
    inputs.set(value, input);
  }

  fieldset.append(legend, row);
  card.append(
    fieldset,
    element('p', 'modn-muted', 'Follows Windows appearance when set to System. Game themes still apply per game.'),
    note,
  );

  const unsubscribe = onAppearanceChange((mode) => {
    if (!pending) {
      syncRadios(mode);
    }
  });
  card.destroy = unsubscribe;
  return card;
}
