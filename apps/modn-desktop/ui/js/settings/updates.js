import { checkForUpdate, installUpdate, setUpdateSettings, updateSettings } from '../api.js';
import { button, element } from '../home/dom.js';
import { messageFor } from '../messages.js';

const CHANNELS = [
  ['stable', 'Stable'],
  ['nightly', 'Nightly'],
];

function unavailableText(reason) {
  if (reason === 'unsigned_build') {
    return 'Automatic updates are unavailable in unsigned builds.';
  }
  if (reason === 'dev_or_portable') {
    return 'Automatic updates are unavailable in development or portable builds.';
  }
  return 'Automatic updates are unavailable for this build.';
}

function resultText(result, currentVersion) {
  if (!result) {
    return '';
  }
  if (result.status === 'available') {
    return `Modn v${result.version} is available.`;
  }
  if (result.status === 'up_to_date') {
    return `Modn v${result.version || currentVersion} is up to date.`;
  }
  if (result.status === 'unavailable') {
    return unavailableText(result.reason);
  }
  if (result.status === 'installing') {
    return 'Restarting to install the update…';
  }
  if (result.status === 'error') {
    return result.message || messageFor(null);
  }
  return '';
}

/**
 * Updates section: current app version, update channel, startup check toggle,
 * manual update checks and signed in-app update installation.
 * @param {{load?: typeof updateSettings, save?: typeof setUpdateSettings, check?: typeof checkForUpdate, install?: typeof installUpdate}} [api]
 * @returns {HTMLElement}
 */
export function createUpdatesSection(api = {}) {
  const loadSettings = api.load ?? updateSettings;
  const saveSettings = api.save ?? setUpdateSettings;
  const requestCheck = api.check ?? checkForUpdate;
  const requestInstall = api.install ?? installUpdate;

  const card = element('section', 'modn-card modn-settings__section modn-updates');
  card.dataset.testid = 'settings-updates';
  card.setAttribute('aria-label', 'Updates');
  card.append(element('h2', undefined, 'Updates'));

  const versionRow = element('div', 'modn-updates__version');
  const versionText = element('p', undefined, 'Modn version: checking…');
  versionText.dataset.testid = 'settings-updates-version';
  const checkButton = button(
    'Check for updates',
    'settings-check-update',
    'Check for a newer version of Modn',
    'modn-button modn-button--secondary',
  );
  versionRow.append(versionText, checkButton);

  const result = element('p', 'modn-muted', '');
  result.dataset.testid = 'settings-updates-result';
  result.setAttribute('role', 'status');

  const notes = element('p', 'modn-muted', '');
  notes.dataset.testid = 'settings-updates-notes';
  notes.hidden = true;

  const installActions = element('div', 'modn-settings__actions');
  installActions.hidden = true;
  const installButton = button(
    'Update & Restart',
    'settings-install-update',
    'Download, install, and restart Modn',
    'modn-button',
  );
  installActions.append(installButton);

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

  card.append(
    versionRow,
    result,
    notes,
    installActions,
    fieldset,
    startupLabel,
    description,
    note,
  );

  let state = { version: '', channel: 'stable', checkOnStartup: true };
  let update = null;
  let busy = false;
  let checking = false;
  let installing = false;

  function locked() {
    return busy || checking || installing;
  }

  function render() {
    versionText.textContent = state.version
      ? `Installed version: v${state.version}`
      : 'Installed version: unknown';
    for (const [value, input] of channelInputs) {
      input.checked = state.channel === value;
      input.disabled = locked();
    }
    startupBox.checked = state.checkOnStartup;
    startupBox.disabled = locked();
    checkButton.disabled = locked();
    checkButton.textContent = checking ? 'Checking…' : 'Check for updates';
    installButton.disabled = locked();
    installButton.textContent = installing ? 'Installing…' : 'Update & Restart';
    result.textContent = resultText(update, state.version);
    const available = update?.status === 'available';
    notes.textContent = available ? update.notes || '' : '';
    notes.hidden = !available || !update.notes;
    installButton.hidden = !available;
    installActions.hidden = !available;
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
      if (next.channel !== undefined && next.channel !== previous.channel) {
        update = null;
      }
      note.textContent = 'Update preferences saved.';
    } catch (error) {
      state = previous;
      note.textContent = messageFor(error);
    } finally {
      busy = false;
      render();
    }
  }

  async function runCheck() {
    if (locked()) {
      return;
    }
    checking = true;
    note.textContent = '';
    render();
    try {
      update = await requestCheck();
    } catch (error) {
      update = { status: 'error', message: messageFor(error) };
    } finally {
      checking = false;
      render();
    }
  }

  async function runInstall() {
    if (locked()) {
      return;
    }
    installing = true;
    render();
    try {
      const response = await requestInstall();
      update =
        response?.status === 'unavailable' || response?.status === 'up_to_date'
          ? response
          : { status: 'installing' };
    } catch (error) {
      update = { status: 'error', message: messageFor(error) };
    } finally {
      installing = false;
      render();
    }
  }

  for (const [value, input] of channelInputs) {
    input.addEventListener('change', () => {
      if (input.checked && !locked() && value !== state.channel) {
        void commit({ channel: value });
      }
    });
  }
  startupBox.addEventListener('change', () => {
    if (!locked()) {
      void commit({ checkOnStartup: startupBox.checked });
    }
  });
  checkButton.addEventListener('click', () => {
    void runCheck();
  });
  installButton.addEventListener('click', () => {
    void runInstall();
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
