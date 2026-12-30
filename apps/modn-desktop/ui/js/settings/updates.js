import { checkForUpdate, installUpdate, setUpdateSettings, updateSettings } from '../api.js';
import { button, element } from '../home/dom.js';
import { messageFor } from '../messages.js';
import { createOperationButton, isOperationActive } from '../op-button.js';
import { createLatestSave } from './latest-save.js';
import { dropUpdateOffer, receiveUpdateOffers } from './update-offer.js';

const CHANNELS = [
  ['stable', 'Stable'],
  ['nightly', 'Nightly'],
];

function settingsFrom(answer, version) {
  return {
    version: answer?.version || version,
    channel: answer?.channel === 'nightly' ? 'nightly' : 'stable',
    checkOnStartup: answer?.checkOnStartup === true,
  };
}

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
    return `Installing Modn v${result.version}. Modn restarts when the installer is ready.`;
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
  const install = createOperationButton({
    label: 'Update & Restart',
    action: 'App update',
    testId: 'settings-install-update',
    ariaLabel: 'Download, install, and restart Modn',
    offerUndo: false,
    run: ({ runId }) => requestInstall({ runId, version: update.version }),
    onCommitted: (answer) => {
      update = answer?.status ? answer : { ...update, status: 'installing' };
    },
    onDone: () => {},
    onError: (message) => {
      note.textContent = message;
    },
    onStateChange: (name) => {
      installing = isOperationActive(name);
      if (name === 'preparing') {
        note.textContent = '';
      }
      render();
    },
  });
  installActions.append(install.element);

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
    'Stable receives tested releases. Nightly receives the latest builds from main. When you change from Nightly to Stable, you keep the nightly version until a newer stable version is out. Each check asks GitHub, which sees your IP address. Modn installs an update only after you select Update & Restart.',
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
  let loading = false;
  let checking = false;
  let installing = false;

  function locked() {
    return loading || checking || installing;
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
    install.setExternalDisabled(loading || checking);
    result.textContent = resultText(update, state.version);
    const available = update?.status === 'available';
    notes.textContent = available ? update.notes || '' : '';
    notes.hidden = !available || !update.notes;
    installActions.hidden = !available;
  }

  let saved = state;
  const save = createLatestSave({
    save: saveSettings,
    onSaved: (answer) => {
      saved = settingsFrom(answer, saved.version);
    },
    onSettled: (error) => {
      state = saved;
      note.textContent = error ? messageFor(error) : 'Update preferences saved.';
      render();
    },
  });

  function choose(next) {
    if (next.channel && next.channel !== state.channel) {
      update = null;
    }
    state = { ...state, ...next };
    note.textContent = '';
    render();
    void save({ channel: state.channel, checkOnStartup: state.checkOnStartup });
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

  for (const [value, input] of channelInputs) {
    input.addEventListener('change', () => {
      if (input.checked && !locked() && value !== state.channel) {
        choose({ channel: value });
      }
    });
  }
  startupBox.addEventListener('change', () => {
    if (!locked()) {
      choose({ checkOnStartup: startupBox.checked });
    }
  });
  checkButton.addEventListener('click', () => {
    void runCheck();
  });

  async function load() {
    loading = true;
    render();
    try {
      saved = settingsFrom(await loadSettings(), '');
      state = saved;
    } catch (error) {
      note.textContent = messageFor(error);
    } finally {
      loading = false;
      render();
    }
  }

  let stopOffers = () => {};
  let destroyed = false;
  card.ready = load().then(() => {
    if (!destroyed) {
      stopOffers = receiveUpdateOffers((found) => {
        if (!locked()) {
          update = { status: 'available', version: found.version, notes: found.notes };
          render();
          void install.start();
        }
      });
    }
  });
  card.destroy = () => {
    destroyed = true;
    dropUpdateOffer();
    stopOffers();
    void install.cancel();
    install.destroy();
  };
  return card;
}
