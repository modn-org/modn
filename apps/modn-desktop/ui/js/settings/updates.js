import { setUpdateSettings, updateSettings } from '../api.js';
import { element } from '../home/dom.js';
import { messageFor } from '../messages.js';

const CHANNELS = [
  ['stable', 'Stable'],
  ['nightly', 'Nightly'],
];

/**
 * Updates section: current app version, Stable/Nightly update channel, and
 * automatic startup update check toggle.
 * @param {{load?: typeof updateSettings, save?: typeof setUpdateSettings}} [api]
 * @returns {HTMLElement}
 */
export function createUpdatesSection(api = {}) {
  const loadSettings = api.load ?? updateSettings;
  const saveSettings = api.save ?? setUpdateSettings;

  const card = element('section', 'modn-card modn-settings__section modn-updates');
  card.dataset.testid = 'settings-updates';
  card.setAttribute('aria-label', 'Updates');
  card.append(element('h2', undefined, 'Updates'));

  const versionRow = element('div', 'modn-updates__version');
  const versionText = element('p', undefined, 'Modn version: checking…');
  versionText.dataset.testid = 'settings-updates-version';
  versionRow.append(versionText);

  const fieldset = element('fieldset', 'modn-settings__fieldset');
  const legend = element('legend', 'modn-settings__legend', 'Update channel');
  const choicesRow = element('div', 'modn-settings__choices');

  const channelInputs = new Map();
  for (const [value, labelText] of CHANNELS) {
    const id = `settings-channel-${value}`;
    const label = element('label', 'modn-settings__choice');
    label.setAttribute('for', id);
    const input = document.createElement('input');
    input.type = 'radio';
    input.id = id;
    input.name = 'modn-update-channel';
    input.value = value;
    input.dataset.testid = `settings-channel-${value}`;
    input.disabled = true;
    label.append(input, element('span', undefined, labelText));
    choicesRow.append(label);
    channelInputs.set(value, input);
  }
  fieldset.append(legend, choicesRow);

  const startupLabel = element('label', 'modn-settings__choice');
  startupLabel.setAttribute('for', 'settings-check-on-startup');
  const startupBox = document.createElement('input');
  startupBox.type = 'checkbox';
  startupBox.id = 'settings-check-on-startup';
  startupBox.dataset.testid = 'settings-check-on-startup';
  startupBox.disabled = true;
  startupLabel.append(
    startupBox,
    element('span', undefined, 'Check for updates automatically on startup'),
  );

  const description = element(
    'p',
    'modn-muted',
    'Stable receives tested releases. Nightly receives the latest builds from main. When a signed update is available, Modn notifies you before restarting.',
  );
  const note = element('p', 'modn-muted', '');
  note.dataset.testid = 'settings-updates-note';
  note.setAttribute('role', 'status');

  card.append(versionRow, fieldset, startupLabel, description, note);

  let state = { version: '', channel: 'stable', checkOnStartup: true };
  let busy = false;

  function render() {
    versionText.textContent = state.version
      ? `Installed version: v${state.version}`
      : 'Installed version: unknown';
    for (const [value, input] of channelInputs) {
      input.checked = state.channel === value;
      input.disabled = busy;
    }
    startupBox.checked = state.checkOnStartup;
    startupBox.disabled = busy;
  }

  async function commit(next) {
    const previous = state;
    busy = true;
    note.textContent = '';
    state = { ...state, ...next };
    render();
    try {
      const saved = await saveSettings({
        channel: state.channel,
        checkOnStartup: state.checkOnStartup,
      });
      state = {
        version: saved?.version || state.version,
        channel: saved?.channel === 'nightly' ? 'nightly' : 'stable',
        checkOnStartup: saved?.checkOnStartup !== false,
      };
      note.textContent = 'Update preferences saved.';
    } catch (error) {
      state = previous;
      note.textContent = messageFor(error);
    } finally {
      busy = false;
      render();
    }
  }

  for (const [value, input] of channelInputs) {
    input.addEventListener('change', () => {
      if (input.checked && !busy && value !== state.channel) {
        void commit({ channel: value });
      }
    });
  }
  startupBox.addEventListener('change', () => {
    if (!busy) {
      void commit({ checkOnStartup: startupBox.checked });
    }
  });

  async function load() {
    busy = true;
    render();
    try {
      const loaded = await loadSettings();
      state = {
        version: loaded?.version || '',
        channel: loaded?.channel === 'nightly' ? 'nightly' : 'stable',
        checkOnStartup: loaded?.checkOnStartup !== false,
      };
    } catch (error) {
      note.textContent = messageFor(error);
    } finally {
      busy = false;
      render();
    }
  }

  card.ready = load();
  return card;
}
