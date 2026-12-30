import { play } from '../api.js';
import { gameLabel } from '../home/data.js';
import { messageFor } from '../messages.js';
import { displayPath } from '../path.js';
import { showToast } from '../toast.js';
import { element } from './dom.js';
import { pageHref } from './pages.js';

function installationPicker(ctx, installations, currentPage) {
  const field = element('label', 'modn-library__installation');
  field.append(element('span', 'modn-library__label', 'Installation'));
  const select = document.createElement('select');
  select.className = 'modn-select';
  select.dataset.testid = 'library-installation';
  select.setAttribute('aria-label', 'Installation');
  for (const game of installations) {
    const option = document.createElement('option');
    option.value = game.path;
    option.textContent = displayPath(game.path);
    option.selected = game.path === ctx.path;
    select.append(option);
  }
  select.addEventListener('change', () => {
    window.location.hash = pageHref({ gameId: ctx.gameId, path: select.value }, currentPage());
  });
  field.append(select);
  return field;
}

function playButton(ctx) {
  const button = element('button', 'modn-button', 'Play');
  button.type = 'button';
  button.dataset.testid = 'library-play';
  button.setAttribute('aria-label', `Play ${ctx.gameId}`);
  button.disabled = !ctx.path;
  button.addEventListener('click', async () => {
    if (!ctx.path) {
      return;
    }
    button.disabled = true;
    try {
      await play({ gameId: ctx.gameId, path: ctx.path });
    } catch (error) {
      showToast(messageFor(error));
    } finally {
      button.disabled = !ctx.path;
    }
  });
  return button;
}

/**
 * The banner of a game: its name, the installation picker, the active profile
 * and Play.
 * @param {{gameId: string, path: string}} ctx
 * @param {{path: string}[]} installations
 * @param {() => import('./pages.js').PageId} currentPage
 * @returns {{element: HTMLElement, actions: HTMLElement,
 *   showProfile: (name: string) => void}}
 */
export function createHeader(ctx, installations, currentPage) {
  const header = element('header', 'modn-view__header modn-library__hero');
  const titles = element('div', 'modn-row__text');
  titles.append(element('h1', 'modn-library__title', gameLabel(ctx.gameId)));
  titles.append(
    element(
      'p',
      'modn-muted',
      ctx.path ? displayPath(ctx.path) : 'No installation selected.',
    ),
  );
  if (installations.length > 1) {
    titles.append(installationPicker(ctx, installations, currentPage));
  }
  const profile = element('a', 'modn-link modn-library__profile');
  profile.href = pageHref(ctx, 'profiles');
  profile.dataset.testid = 'library-profile';
  profile.hidden = true;
  titles.append(profile);
  const actions = element('div', 'modn-actions modn-library__actions');
  actions.append(playButton(ctx));
  header.append(titles, actions);

  function showProfile(name) {
    profile.textContent = `Profile: ${name}`;
    profile.hidden = name === '';
  }

  return { element: header, actions, showProfile };
}
