import { planProfileOrder, setProfileOrder } from '../api.js';
import { messageFor } from '../messages.js';
import { showToast } from '../toast.js';
import { element } from './dom.js';
import { packageNames } from './package-names.js';
import { createReorder, placeItem } from './reorder.js';

const INTRO =
  'When two mods write the same file, the game uses the file of the mod that is higher in this list. Drag a mod, or use its buttons.';

const isRefused = (error) => error?.code === 'INVALID_ARGUMENTS';
const sameOrder = (one, other) =>
  one.length === other.length && one.every((id, index) => id === other[index]);

function winnerText(changes) {
  if (changes.length === 0) {
    return 'No file changes its winner.';
  }
  return changes.length === 1
    ? '1 file changes its winner.'
    : `${changes.length} files change their winner.`;
}

/**
 * The priority order of the active profile, winner first. The user collects
 * moves, sees which files get another winner, and applies all moves at once.
 * Nothing changes before Apply.
 * @param {{gameId: string, path: string}} ctx
 * @param {{onApplied: () => void|Promise<void>, onStale: () => void|Promise<void>,
 *   onPending: () => void}} options `onStale` runs when the profile has other
 *   mods than the list
 * @returns {{element: HTMLElement, hold: () => () => void,
 *   show: (profile: Object|null) => void, loadNames: () => Promise<void>,
 *   nameOf: (id: string) => string,
 *   showTallies: (tallies: Map<string, string>) => void, destroy: () => void}}
 *   `hold` stops Apply while something else reads or writes the profile. It
 *   returns the function that ends the stop and compares the moves again.
 *   `loadNames` replaces package IDs by mod names, when the page is open.
 *   `showTallies` says how many shared files each mod wins and loses
 */
export function createPriority(ctx, { onApplied, onStale, onPending }) {
  const section = element('section', 'modn-priority');
  section.dataset.testid = 'priority';
  const title = element('h3', 'modn-priority__title', 'Priority');
  title.id = 'modn-priority-title';
  title.tabIndex = -1;
  section.setAttribute('aria-labelledby', title.id);
  const list = element('ol', 'modn-priority__list');
  list.setAttribute('aria-labelledby', title.id);
  const status = element('p', 'modn-status');
  status.setAttribute('role', 'status');
  status.dataset.testid = 'priority-status';
  const review = element('div', 'modn-priority__review');
  review.dataset.testid = 'priority-review';
  const files = element('ul', 'modn-files');
  files.setAttribute('aria-label', 'Files that change their winner');
  const apply = element('button', 'modn-button', 'Apply order');
  apply.type = 'button';
  apply.dataset.testid = 'priority-apply';
  const discard = element('button', 'modn-button modn-button--quiet', 'Discard moves');
  discard.type = 'button';
  discard.dataset.testid = 'priority-discard';
  const actions = element('div', 'modn-actions');
  actions.append(apply, discard);
  review.append(files, actions);
  section.append(title, element('p', 'modn-muted', INTRO), list, status, review);
  section.hidden = true;

  const rows = new Map();
  let names = new Map();
  let tallies = new Map();
  let drawn = '';
  let profile = null;
  let saved = [];
  let order = [];
  let latest = 0;
  let busy = false;
  let holds = 0;
  let stale = false;
  let applyHadFocus = false;
  let destroyed = false;

  const reorder = createReorder(list, {
    canMove: () => !busy,
    onMove: (item, to) => move(order.find((id) => rows.get(id).item === item), to),
  });
  const nameOf = (id) => names.get(id) || id;

  function say(message, isError = false) {
    status.textContent = message;
    status.classList.toggle('modn-status--error', isError);
  }

  function moveButton(id, step, label, sign) {
    const button = element('button', 'modn-button modn-button--quiet', sign);
    button.type = 'button';
    button.dataset.testid = step < 0 ? 'priority-up' : 'priority-down';
    button.setAttribute('aria-label', `Move ${nameOf(id)} ${label}`);
    button.addEventListener('click', () => move(id, order.indexOf(id) + step));
    return button;
  }

  function rowOf({ package: id, enabled }) {
    const item = element('li', 'modn-card modn-priority__item');
    item.dataset.testid = `priority-${id}`;
    const handle = element('span', 'modn-priority__handle', '⠿');
    handle.setAttribute('aria-hidden', 'true');
    const rank = element('span', 'modn-priority__rank');
    const name = element('span', 'modn-priority__name', nameOf(id));
    const tally = element('span', 'modn-priority__tally modn-muted');
    const up = moveButton(id, -1, 'up', '↑');
    const down = moveButton(id, 1, 'down', '↓');
    const moves = element('div', 'modn-actions modn-priority__moves');
    moves.append(up, down);
    item.append(handle, rank, name, tally);
    if (!enabled) {
      item.append(element('span', 'modn-tag', 'Disabled'));
    }
    item.append(moves);
    reorder.watch(handle, item);
    return { item, rank, tally, up, down };
  }

  function mark() {
    order.forEach((id, index) => {
      const { rank, tally, up, down } = rows.get(id);
      rank.textContent = String(index + 1);
      tally.textContent = tallies.get(id) ?? '';
      up.disabled = busy || index === 0;
      down.disabled = busy || index === order.length - 1;
    });
    discard.disabled = busy;
    review.hidden = sameOrder(order, saved);
  }

  /** Moves the focus of a disabled Apply button, which the browser drops. */
  function returnFocus(target) {
    if (applyHadFocus && document.activeElement === document.body) {
      target.focus();
    }
    applyHadFocus = false;
  }

  function freeze() {
    latest += 1;
    applyHadFocus ||= document.activeElement === apply;
    apply.disabled = true;
  }

  function offerApply() {
    apply.disabled = false;
    returnFocus(apply);
  }

  function hold() {
    freeze();
    holds += 1;
    return () => {
      holds -= 1;
      compareAgain();
    };
  }

  function focusedMove() {
    const { activeElement } = document;
    for (const [id, { up, down }] of rows) {
      if (activeElement === up || activeElement === down) {
        return () => {
          const row = rows.get(id);
          const [first, other] = activeElement === up ? [row?.up, row?.down] : [row?.down, row?.up];
          (first?.disabled ? other : first)?.focus();
        };
      }
    }
    return () => {};
  }

  function draw() {
    const focusAgain = focusedMove();
    drawn = lookOf();
    reorder.cancel();
    rows.clear();
    for (const member of profile.packages) {
      rows.set(member.package, rowOf(member));
    }
    list.replaceChildren(...order.map((id) => rows.get(id).item));
    mark();
    focusAgain();
  }

  function lookOf() {
    return JSON.stringify([
      order,
      profile.packages.map(({ package: id, enabled }) => [id, nameOf(id), enabled]),
    ]);
  }

  function move(id, to) {
    const { activeElement } = document;
    order = order.filter((other) => other !== id);
    order.splice(to, 0, id);
    const { item, up, down } = rows.get(id);
    placeItem(list, item, to);
    mark();
    drawn = lookOf();
    if (activeElement === up && up.disabled) {
      down.focus();
    } else if (activeElement === down && down.disabled) {
      up.focus();
    }
    void compare(`${nameOf(id)} is now ${to + 1} of ${order.length}.`);
  }

  async function fail(error) {
    if (isRefused(error)) {
      order = [...saved];
      draw();
      await onStale();
      say('The mods of this profile changed. Modn discarded the moves.', true);
      returnFocus(title);
      return;
    }
    say(messageFor(error), true);
    returnFocus(title);
    if (error?.code === 'PENDING_TRANSACTION') {
      onPending();
    }
  }

  async function compare(moved) {
    freeze();
    const turn = latest;
    files.replaceChildren();
    say(moved);
    if (holds > 0 || sameOrder(order, saved)) {
      return;
    }
    try {
      const { changes } = await planProfileOrder({ ...ctx, name: profile.name, packages: order });
      if (destroyed || turn !== latest) {
        return;
      }
      say(`${moved} ${winnerText(changes)}`);
      files.replaceChildren(...changes.map(fileRow));
      offerApply();
    } catch (error) {
      if (!destroyed && turn === latest) {
        await fail(error);
      }
    }
  }

  function fileRow({ path, from, to }) {
    const row = element('li', 'modn-files__row');
    row.append(
      element('span', 'modn-files__path', path),
      element('span', 'modn-muted', [from, to].filter(Boolean).map(nameOf).join(' → ')),
    );
    return row;
  }

  apply.addEventListener('click', async () => {
    freeze();
    busy = true;
    mark();
    say('Applying the order…');
    const applied = [...order];
    try {
      await setProfileOrder({ ...ctx, name: profile.name, packages: applied });
      saved = applied;
      applyHadFocus = false;
      say('');
      showToast('Priority order applied');
      if (!destroyed) {
        title.focus();
        await onApplied();
      }
    } catch (error) {
      if (holds === 0 && !isRefused(error)) {
        offerApply();
      }
      if (!destroyed) {
        await fail(error);
      }
    } finally {
      busy = false;
      mark();
      if (stale) {
        stale = false;
        compareAgain(status.textContent);
      }
    }
  });

  function compareAgain(before = 'This order is not applied yet.') {
    if (busy) {
      stale = true;
    } else if (!destroyed && !sameOrder(order, saved)) {
      void compare(before);
    }
  }

  discard.addEventListener('click', () => {
    latest += 1;
    applyHadFocus = false;
    order = [...saved];
    draw();
    say('The moves are discarded.');
    title.focus();
  });

  return {
    element: section,
    nameOf,
    showTallies(next) {
      tallies = next;
      mark();
    },
    hold,
    show(next) {
      const packages = next?.packages ?? [];
      const ids = packages.map((member) => member.package);
      section.hidden = ids.length < 2;
      const kept = profile?.name === next?.name && sameOrder(ids, saved);
      profile = next;
      saved = ids;
      if (!kept) {
        latest += 1;
        order = [...ids];
        say('');
      }
      if (!section.hidden && lookOf() !== drawn) {
        draw();
      }
    },
    async loadNames() {
      if (section.hidden || order.every((id) => names.has(id))) {
        return;
      }
      names = await packageNames(ctx).catch(() => names);
      if (!destroyed && !section.hidden && lookOf() !== drawn) {
        draw();
      }
    },
    destroy() {
      destroyed = true;
      reorder.cancel();
    },
  };
}
