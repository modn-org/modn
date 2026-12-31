import { nexusAuthClear, nexusAuthLogin, nexusAuthStatus } from '../api.js';
import { button, element } from '../home/dom.js';
import { messageFor } from '../messages.js';
import { createOperationButton } from '../op-button.js';

function statusText(auth) {
  if (!auth?.signedIn) {
    return 'Not signed in to Nexus Mods.';
  }
  if (auth.source === 'environment') {
    return 'Signed in via MODN_NEXUS_API_KEY environment variable.';
  }
  return 'Signed in to Nexus Mods (stored in the credential store of your system).';
}

/**
 * Accounts section: Nexus Mods SSO sign-in and sign-out. The API key stays in
 * Rust and the OS credential store and never enters the webview.
 * @param {{status?: typeof nexusAuthStatus, login?: typeof nexusAuthLogin, clear?: typeof nexusAuthClear}} [api]
 * @returns {HTMLElement}
 */
export function createAccountsSection(api = {}) {
  const fetchStatus = api.status ?? nexusAuthStatus;
  const runLogin = api.login ?? nexusAuthLogin;
  const runClear = api.clear ?? nexusAuthClear;

  const card = element('section', 'modn-card modn-settings__section');
  card.dataset.testid = 'settings-accounts';
  card.setAttribute('aria-label', 'Accounts');
  card.append(element('h2', undefined, 'Accounts'));

  const statusLine = element('p', undefined, 'Checking Nexus Mods sign-in…');
  statusLine.dataset.testid = 'settings-nexus-status';
  const info = element(
    'p',
    'modn-muted',
    'Signing in opens Nexus Mods in your browser for approval. Your API key is stored in the credential store of your system and never reaches the app window.',
  );
  const note = element('p', 'modn-muted', '');
  note.dataset.testid = 'settings-nexus-note';
  note.setAttribute('role', 'status');

  const actions = element('div', 'modn-settings__actions');
  const signInButton = createOperationButton({
    label: 'Sign in with Nexus Mods',
    action: 'Nexus sign-in',
    testId: 'settings-nexus-login',
    ariaLabel: 'Sign in to Nexus Mods in your browser',
    offerUndo: false,
    run: ({ runId }) => runLogin({ runId }),
    onStateChange: (name) => {
      if (name === 'preparing') {
        note.textContent = '';
      }
    },
    onCommitted: () => {
      note.textContent = 'Signed in to Nexus Mods.';
    },
    onSettled: load,
    onError: (message) => {
      note.textContent = message;
    },
  });
  const signOutButton = button(
    'Sign out',
    'settings-nexus-logout',
    'Sign out of Nexus Mods and remove the saved credential',
    'modn-button modn-button--secondary',
  );
  signOutButton.hidden = true;
  actions.append(signInButton.element, signOutButton);

  card.append(statusLine, info, actions, note);

  let current = { signedIn: false, source: null };

  function renderAuth(next) {
    current = next;
    statusLine.textContent = statusText(next);
    const managedCredential = next.signedIn && next.source !== 'environment';
    signOutButton.hidden = !managedCredential;
    signOutButton.disabled = !managedCredential;
    signInButton.setExternalDisabled(next.signedIn && next.source === 'environment');
  }

  async function load() {
    signOutButton.disabled = true;
    try {
      const auth = await fetchStatus();
      renderAuth({
        signedIn: auth?.signedIn === true,
        source: auth?.source ?? null,
      });
    } catch (error) {
      statusLine.textContent = 'Nexus Mods sign-in status unavailable.';
      note.textContent = messageFor(error);
    }
  }

  signOutButton.addEventListener('click', async () => {
    signOutButton.disabled = true;
    note.textContent = '';
    try {
      await runClear();
      renderAuth({ signedIn: false, source: null });
      note.textContent = 'Signed out of Nexus Mods.';
    } catch (error) {
      renderAuth(current);
      note.textContent = messageFor(error);
    }
  });

  card.ready = load();
  card.destroy = () => {
    void signInButton.cancel();
    signInButton.destroy();
  };
  return card;
}
