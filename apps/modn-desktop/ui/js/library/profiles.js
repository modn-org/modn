import { deleteProfile, listProfiles } from '../api.js';
import { messageFor } from '../messages.js';
import { showToast } from '../toast.js';
import { createConflicts } from './conflicts.js';
import { element } from './dom.js';
import { pageHref } from './pages.js';
import { createPriority } from './priority.js';
import { createProfileForm } from './profile-form.js';
import { createSwitchReview } from './profile-switch.js';

const INTRO =
  'A profile is a set of mods for this installation. The game uses the mods of the active profile. Uninstall removes a mod from every profile.';

function contents({ packages }) {
  if (packages.length === 0) {
    return 'No mods';
  }
  const off = packages.filter((member) => !member.enabled).length;
  const mods = `${packages.length} mod${packages.length === 1 ? '' : 's'}`;
  return off > 0 ? `${mods}, ${off} disabled` : mods;
}

/**
 * The Profiles page: every profile of the installation, a review before each
 * switch, the priority order and the file conflicts of the active profile, and
 * the form for a new profile.
 * @param {{gameId: string, path: string}} ctx
 * @param {{onSwitched: () => void|Promise<void>, onActive: (name: string) => void,
 *   onPending: () => void}} options `onActive` receives the active profile
 *   after each load
 * @returns {{element: HTMLElement, load: () => Promise<void>,
 *   opened: () => Promise<void>, hold: () => () => void, destroy: () => void}}
 *   `opened` runs at each visit of the page. `hold` stops a switch and Apply of
 *   the priority order until the caller runs the function that it returns
 */
export function createProfiles(ctx, { onSwitched, onActive, onPending }) {
  const page = element('div', 'modn-profiles');
  page.dataset.testid = 'profiles';
  const status = element('p', 'modn-status');
  status.setAttribute('role', 'status');
  status.dataset.testid = 'profiles-status';
  const list = element('ul', 'modn-profiles__list');
  list.setAttribute('aria-label', 'Profiles');
  const form = createProfileForm(ctx, {
    active: () => profiles.find((profile) => profile.active)?.name ?? null,
    onCreated: async (name) => {
      showToast(`Profile ${name} created`);
      await load();
    },
    onPending,
  });
  form.element.hidden = true;
  const priority = createPriority(ctx, { onApplied: onSwitched, onStale: load, onPending });
  const conflicts = createConflicts(ctx, {
    nameOf: priority.nameOf,
    onTallies: priority.showTallies,
    hold,
    onRepaired: onSwitched,
    onPending,
  });
  const intro = element('div');
  intro.append(element('p', 'modn-muted', INTRO), status);
  page.append(intro, list, priority.element, conflicts.element, form.element);
  const rows = new Map();
  let profiles = [];
  let review = null;
  let loads = 0;
  let holds = 0;
  let free = null;
  let destroyed = false;
  let open = false;

  function showError(message) {
    status.textContent = message;
    status.classList.toggle('modn-status--error', message !== '');
  }

  function closeReview() {
    if (!review) {
      return;
    }
    const { name, view } = review;
    const { activeElement } = document;
    const focused = activeElement === document.body || view.element.contains(activeElement);
    review = null;
    view.destroy();
    view.element.remove();
    draw();
    if (focused) {
      focusProfile(name);
    }
  }

  /** Answers whether the switch to `name` can start. */
  async function openReview(name) {
    if (review) {
      if (review.view.isBusy()) {
        return false;
      }
      closeReview();
    }
    const view = createSwitchReview(ctx, name, {
      onSettled: onSwitched,
      onClose: closeReview,
      onSwitchBack: switchBack,
      onPending,
      whenFree: () => free?.promise ?? null,
    });
    review = { name, view };
    draw();
    view.title.focus();
    return (await view.load()) && review?.view === view;
  }

  function hold() {
    const release = priority.hold();
    holds += 1;
    free ??= Promise.withResolvers();
    if (review && !review.view.isBusy()) {
      review.view.hold();
    }
    return () => {
      holds -= 1;
      release();
      if (holds === 0) {
        const waiting = free;
        free = null;
        renewReview();
        waiting.resolve();
      }
    };
  }

  function renewReview() {
    if (!review || review.view.isBusy()) {
      return;
    }
    if (profiles.some(({ name, active }) => name === review.name && !active)) {
      void review.view.load();
    } else {
      closeReview();
    }
  }

  async function switchBack(name) {
    window.location.hash = pageHref(ctx, 'profiles');
    if (!destroyed && (await openReview(name))) {
      review.view.start();
    }
  }

  async function remove(name, button) {
    const hadFocus = document.activeElement === button;
    button.disabled = true;
    try {
      if (await deleteProfile({ ...ctx, name })) {
        showToast(`Profile ${name} deleted`);
        await load();
        focusProfile('');
      }
    } catch (error) {
      if (error?.code === 'PENDING_TRANSACTION') {
        onPending();
      } else {
        showToast(messageFor(error));
      }
    } finally {
      button.disabled = false;
      if (hadFocus && document.activeElement === document.body) {
        button.focus();
      }
    }
  }

  function focusProfile(name) {
    const known = rows.get(name) || rows.get(profiles.find((profile) => profile.active)?.name);
    (known?.change || known?.title)?.focus();
  }

  function row(profile) {
    const item = element('li', 'modn-card modn-profiles__item');
    item.dataset.testid = `profile-${profile.name}`;
    const line = element('div', 'modn-profiles__line');
    const text = element('div', 'modn-profiles__text');
    const title = element('h3', 'modn-profiles__name', profile.name);
    title.tabIndex = -1;
    text.append(title);
    if (profile.active) {
      text.append(element('span', 'modn-tag', 'Active'));
    }
    text.append(element('span', 'modn-muted', contents(profile)));
    line.append(text);
    let change = null;
    const reviewed = review?.name === profile.name;
    if (!profile.active && !reviewed) {
      const actions = element('div', 'modn-actions');
      change = element('button', 'modn-button', 'Switch…');
      change.type = 'button';
      change.dataset.testid = 'profile-switch';
      change.setAttribute('aria-label', `Switch to ${profile.name}…`);
      change.addEventListener('click', () => void openReview(profile.name));
      const drop = element('button', 'modn-button modn-button--quiet', 'Delete');
      drop.type = 'button';
      drop.dataset.testid = 'profile-delete';
      drop.setAttribute('aria-label', `Delete the profile ${profile.name}`);
      drop.addEventListener('click', () => void remove(profile.name, drop));
      actions.append(change, drop);
      line.append(actions);
    }
    item.append(line);
    if (reviewed) {
      item.append(review.view.element);
    }
    rows.set(profile.name, { title, change });
    return item;
  }

  function draw() {
    const { activeElement } = document;
    rows.clear();
    list.replaceChildren(...profiles.map(row));
    if (activeElement !== document.activeElement && list.contains(activeElement)) {
      activeElement.focus();
    }
  }

  async function load() {
    const token = ++loads;
    const release = hold();
    if (profiles.length === 0) {
      status.textContent = 'Loading profiles…';
    }
    try {
      const answer = await listProfiles(ctx);
      if (destroyed || token !== loads) {
        return;
      }
      const before = JSON.stringify(profiles);
      profiles = Array.isArray(answer?.profiles) ? answer.profiles : [];
      showError('');
      form.element.hidden = false;
      if (JSON.stringify(profiles) !== before) {
        draw();
      }
      const active = profiles.find((profile) => profile.active) ?? null;
      onActive(active?.name ?? '');
      priority.show(active);
      if (open) {
        void readDetails();
      }
    } catch (error) {
      if (destroyed || token !== loads) {
        return;
      }
      showError(`The profiles did not load. ${messageFor(error)}`);
      if (error?.code === 'PENDING_TRANSACTION') {
        onPending();
      }
    } finally {
      release();
    }
  }

  function destroy() {
    destroyed = true;
    review?.view.destroy();
    priority.destroy();
    conflicts.destroy();
  }

  async function readDetails() {
    await priority.loadNames();
    await conflicts.load(profiles.find((profile) => profile.active) ?? null);
  }

  async function opened() {
    open = true;
    await (profiles.length > 0 ? load() : readDetails());
  }

  return { element: page, load, opened, hold, destroy };
}
