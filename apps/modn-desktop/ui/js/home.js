import {
  activateGame,
  addGame,
  bucketStatus,
  openLogFolder,
  removeGame,
  updateMainBucket,
} from './api.js';
import { messageFor } from './messages.js';
import { buildCard, clearCardError, setCardBusy, showCardError } from './home/card.js';
import { gameLabel, loadHome, supportedGameIds, supportedSentence } from './home/data.js';
import { button, element, setStatus, statusLine } from './home/dom.js';
import { createAddMenu } from './home/menu.js';
import { createOperationButton } from './op-button.js';
import { catalogUpdateText } from './settings/catalog-result.js';

const SCAN_MESSAGE = 'Scanning this PC for supported games…';

/**
 * @typedef {Object} HomeEntry
 * @property {string} gameId
 * @property {string} path
 * @property {'registered'|'detected'} state
 * @property {string} store
 * @property {boolean} [canRemove]
 */

function installationRoute(entry) {
  return `#/game/${encodeURIComponent(entry.gameId)}?path=${encodeURIComponent(entry.path)}`;
}

function emptyState() {
  const card = element('div', 'modn-card modn-card--empty modn-home__empty');
  card.dataset.testid = 'home-empty';
  card.append(element('h2', undefined, 'No supported games found'));
  card.append(
    element(
      'p',
      'modn-muted',
      'Modn found no registered installation and no supported game on this PC.',
    ),
  );
  card.append(
    element('p', 'modn-muted', `Supported games: ${supportedSentence(supportedGameIds([]))}.`),
  );
  card.append(
    element(
      'p',
      'modn-muted',
      'Select Scan to search this PC again, or Add to choose a game folder.',
    ),
  );
  return card;
}

function stateMismatchCard(status) {
  const card = element('div', 'modn-card modn-card--empty modn-home__empty');
  card.dataset.testid = 'home-state-mismatch';
  card.append(element('h2', undefined, 'Incompatible state database'));
  card.append(
    element(
      'p',
      'modn-muted',
      'Your existing state.sqlite was written by another version of Modn. Modn did not read or change it.',
    ),
  );
  card.append(
    element(
      'p',
      'modn-muted',
      'If an earlier operation was interrupted, run modn recover with that earlier build first. Otherwise, move state.sqlite aside and select Scan to start a fresh state; mod files already on disk stay intact.',
    ),
  );
  const openFolder = button(
    'Open state folder',
    'home-open-log-folder',
    'Open the Modn state and log folder',
    'modn-button modn-button--secondary',
  );
  openFolder.addEventListener('click', () => {
    void openLogFolder().catch((error) => setStatus(status, messageFor(error), true));
  });
  card.append(openFolder);
  return card;
}

function missingMainCard(status, onUpdated) {
  const card = element('section', 'modn-card modn-card--empty modn-home__empty');
  card.dataset.testid = 'home-missing-main';
  card.setAttribute('aria-label', 'Download official catalog');
  card.append(element('h2', undefined, 'Download the official mod catalog'));
  card.append(
    element(
      'p',
      'modn-muted',
      'Modn needs the signed official main catalog before it can detect games and browse mods.',
    ),
  );
  let outcome = '';
  const fetchButton = createOperationButton({
    label: 'Download main catalog',
    action: 'Catalog update',
    testId: 'home-fetch-main',
    ariaLabel: 'Download the official main catalog',
    offerUndo: false,
    run: ({ runId }) => updateMainBucket({ runId }),
    onCommitted: (result) => {
      outcome = catalogUpdateText(result);
    },
    onSettled: async () => {
      if (outcome) {
        await onUpdated(outcome);
      }
    },
    onError: (message) => {
      setStatus(status, message, true);
    },
  });
  card.append(fetchButton.element);
  card.destroy = () => {
    void fetchButton.cancel();
    fetchButton.destroy();
  };
  return card;
}

/**
 * Home view: registered games, detected games, and the actions that change them.
 * @param {HTMLElement} root
 * @param {Object} [_ctx]
 * @param {AbortSignal} [signal]
 */
export async function render(root, _ctx, signal) {
  const view = element('div', 'modn-view modn-home');
  const header = element('header', 'modn-view__header');
  const titles = element('div', 'modn-row__text');
  titles.append(element('h1', undefined, 'Games'));
  titles.append(
    element('p', 'modn-muted', 'Games Modn has registered, and supported games on this PC.'),
  );
  const actions = element('div', 'modn-actions modn-home__actions');
  const scan = button(
    'Scan',
    'home-scan',
    'Scan this PC for supported games',
    'modn-button modn-button--secondary',
  );
  const add = button('Add', 'home-add', 'Add a game folder to Modn', 'modn-button modn-button--quiet');
  actions.append(scan, add);
  header.append(titles, actions);

  const status = statusLine();
  const mainBanner = element('div', 'modn-empty');
  mainBanner.hidden = true;
  const grid = element('div', 'modn-grid modn-home__grid');
  grid.dataset.testid = 'game-grid';
  view.append(header, status, mainBanner, grid);
  root.append(view);

  let entries = [];
  let generation = 0;
  let activeMainCard = null;

  function clearMainBanner() {
    if (activeMainCard) {
      activeMainCard.destroy?.();
      activeMainCard = null;
    }
    mainBanner.replaceChildren();
    mainBanner.hidden = true;
  }

  if (signal) {
    signal.addEventListener('abort', clearMainBanner, { once: true });
  }

  const menu = createAddMenu({
    anchor: add,
    container: actions,
    listGameIds: () => supportedGameIds(entries),
    onPick: (gameId) => {
      void addGameFlow(gameId);
    },
  });

  const handlers = {
    open(entry) {
      menu.close();
      window.location.hash = installationRoute(entry);
    },
    activate(entry, card) {
      void activateFlow(entry, card);
    },
    remove(entry, card, control) {
      void removeFlow(entry, card, control);
    },
  };

  async function refresh(message, notice = '') {
    menu.close();
    const current = ++generation;
    setStatus(status, message);
    grid.setAttribute('aria-busy', 'true');
    const [state, mainStatus] = await Promise.all([
      loadHome(),
      bucketStatus().catch(() => null),
    ]);
    if (current !== generation) {
      return;
    }
    grid.removeAttribute('aria-busy');
    clearMainBanner();
    const mainMissing = mainStatus && mainStatus.present === false;
    if (mainMissing) {
      activeMainCard = missingMainCard(status, (outcome) => refresh(SCAN_MESSAGE, outcome));
      mainBanner.append(activeMainCard);
      mainBanner.hidden = false;
    }
    entries = state.entries;
    grid.replaceChildren();
    if (state.listError) {
      setStatus(status, messageFor(state.listError), true);
      if (state.listError.code === 'STATE_SCHEMA_MISMATCH') {
        grid.append(stateMismatchCard(status));
      }
      return;
    }
    if (entries.length === 0) {
      if (!mainMissing) {
        grid.append(emptyState());
      }
    } else {
      for (const entry of entries) {
        grid.append(buildCard(entry, handlers));
      }
    }
    setStatus(
      status,
      state.detectError && !mainMissing ? messageFor(state.detectError) : notice,
      Boolean(state.detectError && !mainMissing),
    );
  }

  async function activateFlow(entry, card) {
    setCardBusy(card, true);
    clearCardError(card);
    try {
      await activateGame({ gameId: entry.gameId, path: entry.path });
    } catch (error) {
      setCardBusy(card, false);
      showCardError(card, messageFor(error));
      return;
    }
    await refresh('', `Added ${gameLabel(entry.gameId)} to Modn.`);
  }

  async function removeFlow(entry, card, control) {
    control.disabled = true;
    setCardBusy(card, true);
    clearCardError(card);
    try {
      const removed = await removeGame({ gameId: entry.gameId, path: entry.path });
      if (!removed) {
        control.disabled = false;
        setCardBusy(card, false);
        return;
      }
    } catch (error) {
      control.disabled = false;
      setCardBusy(card, false);
      showCardError(card, messageFor(error));
      return;
    }
    await refresh('', `Removed ${gameLabel(entry.gameId)} from Modn.`);
  }

  async function addGameFlow(gameId) {
    add.disabled = true;
    try {
      const added = await addGame({ gameId });
      if (added) {
        await refresh('', `Added ${gameLabel(gameId)} to Modn.`);
      }
    } catch (error) {
      setStatus(status, messageFor(error), true);
    } finally {
      add.disabled = false;
    }
  }

  scan.addEventListener('click', () => {
    scan.disabled = true;
    void refresh(SCAN_MESSAGE).finally(() => {
      scan.disabled = false;
    });
  });

  await refresh(SCAN_MESSAGE);
}

