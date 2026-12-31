import { checkForUpdate, updateSettings } from './api.js';
import * as collection from './collection.js';
import * as details from './details.js';
import * as home from './home.js';
import * as library from './library.js';
import * as settings from './settings.js';
import { offerUpdate } from './settings/update-offer.js';
import { messageFor } from './messages.js';
import { startNxmRouting } from './nxm.js';
import * as online from './online.js';
import { parseRoute } from './route.js';
import { showToast } from './toast.js';
import { clearTheme, loadThemeForGame } from './theme/controller.js';
import { createThemePanel } from './theme/panel.js';

const SCREENS = { home, library, details, collection, online, settings };
const mount = document.getElementById('modn-view');
const themePanel = createThemePanel(document.getElementById('modn-theme-host'));
let navigation = 0;
let activeGame;
let viewController = null;

/**
 * The AbortSignal of the view that owns the screen now.
 * @returns {AbortSignal|null}
 */
export function currentViewSignal() {
  return viewController ? viewController.signal : null;
}

function applyThemeFor(gameId) {
  if (gameId === activeGame) {
    return;
  }
  activeGame = gameId;
  themePanel.setGame(gameId);
  if (gameId === null) {
    clearTheme();
    themePanel.setTheme({ applied: false });
    return;
  }
  void loadThemeForGame(gameId).then((result) => {
    if (gameId !== activeGame) {
      return;
    }
    themePanel.setTheme(result);
  });
}

async function renderRoute() {
  const ctx = parseRoute(window.location.hash);
  const module = SCREENS[ctx.view];
  updateRailCurrent(ctx.view);
  if (module === library && library.showPage(ctx)) {
    return;
  }
  const current = ++navigation;
  applyThemeFor(ctx.gameId || null);
  if (viewController) {
    viewController.abort();
  }
  viewController = new AbortController();
  const { signal } = viewController;
  const routeContainer = document.createElement('div');
  mount.replaceChildren(routeContainer);
  if (!module) {
    const message = document.createElement('p');
    message.className = 'modn-status modn-status--error';
    message.textContent = 'This screen does not exist.';
    routeContainer.append(message);
    mount.focus();
    return;
  }
  try {
    await module.render(routeContainer, ctx, signal);
  } catch (error) {
    if (current !== navigation || !routeContainer.isConnected) {
      return;
    }
    showToast('This screen could not load.');
    throw error;
  } finally {
    if (
      current === navigation &&
      routeContainer.isConnected &&
      !mount.contains(document.activeElement)
    ) {
      mount.focus({ preventScroll: true });
    }
  }
}

function updateRailCurrent(view) {
  const rail = document.body?.querySelector?.('.modn-rail');
  if (!rail) {
    return;
  }
  for (const link of rail.querySelectorAll('.modn-rail__link')) {
    const active =
      (link.dataset.testid === 'nav-home' && view === 'home') ||
      (link.dataset.testid === 'nav-settings' && view === 'settings');
    if (active) {
      link.setAttribute('aria-current', 'page');
    } else {
      link.removeAttribute('aria-current');
    }
  }
}

async function checkForUpdatesOnStartup() {
  try {
    const preferences = await updateSettings();
    if (preferences?.checkOnStartup !== true) {
      return;
    }
    const result = await checkForUpdate();
    if (result?.status !== 'available') {
      return;
    }
    showToast(`Modn v${result.version} is available`, {
      actionLabel: 'Update & Restart',
      lasting: true,
      onAction: () => {
        offerUpdate(result);
        window.location.hash = '#/settings';
      },
    });
  } catch {
    // Startup update checks are best effort and never block the app.
  }
}

window.addEventListener('hashchange', () => {
  void renderRoute();
});

applyThemeFor(null);
void renderRoute();
void checkForUpdatesOnStartup();
void startNxmRouting();
