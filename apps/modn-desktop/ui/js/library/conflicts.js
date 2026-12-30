import { applyProfile, listConflicts } from '../api.js';
import { messageFor } from '../messages.js';
import { showToast } from '../toast.js';
import { element } from './dom.js';

const INTRO =
  'These mods write the same files. The mod that is higher in the priority list wins.';

const files = (count) => (count === 1 ? '1 file' : `${count} files`);

/**
 * @typedef {import('../api/profiles.js').PathConflict} PathConflict
 * @typedef {{winner: string, loser: string, files: PathConflict[]}} ConflictPair
 */

/**
 * Groups the shared files by the mod that wins them and a mod that loses them.
 * @param {PathConflict[]} conflicts
 * @returns {ConflictPair[]}
 */
export function pairsOf(conflicts) {
  const pairs = new Map();
  for (const conflict of conflicts) {
    const [winner, ...losers] = conflict.claims.map((claim) => claim.package);
    for (const loser of losers) {
      const key = JSON.stringify([winner, loser]);
      const pair = pairs.get(key) ?? { winner, loser, files: [] };
      pair.files.push(conflict);
      pairs.set(key, pair);
    }
  }
  return [...pairs.values()];
}

/**
 * Says how many shared files each mod wins and loses.
 * @param {PathConflict[]} conflicts
 * @returns {Map<string, string>} by package ID
 */
export function talliesOf(conflicts) {
  const counts = new Map();
  for (const { claims } of conflicts) {
    claims.forEach((claim, index) => {
      const count = counts.get(claim.package) ?? { wins: 0, loses: 0 };
      count[index === 0 ? 'wins' : 'loses'] += 1;
      counts.set(claim.package, count);
    });
  }
  const text = ({ wins, loses }) =>
    [wins > 0 && `Wins ${files(wins)}`, loses > 0 && `Loses ${files(loses)}`]
      .filter(Boolean)
      .join(' · ');
  return new Map([...counts].map(([id, count]) => [id, text(count)]));
}

/**
 * One pair of mods, with its files behind a disclosure.
 * @param {string} label
 * @param {PathConflict[]} shared
 * @param {(id: string) => string} nameOf
 * @returns {HTMLElement}
 */
export function conflictPair(label, shared, nameOf) {
  const item = element('li');
  const pair = element('details', 'modn-card modn-conflicts__pair');
  const list = element('ul', 'modn-files');
  list.append(
    ...shared.map(({ path, winner, consistent }) => {
      const row = element('li', 'modn-files__row');
      row.append(element('span', 'modn-files__path', path));
      if (!consistent) {
        const found = winner ? `The game has the file of ${nameOf(winner)}` : 'Not in the game';
        row.append(element('span', 'modn-tag', found));
      }
      return row;
    }),
  );
  pair.append(
    element('summary', 'modn-conflicts__summary', `${label} · ${files(shared.length)}`),
    list,
  );
  item.append(pair);
  return item;
}

function summaryOf(conflicts) {
  if (conflicts.length === 0) {
    return 'No two enabled mods of this profile write the same file.';
  }
  return conflicts.length === 1
    ? '1 file is in more than one mod.'
    : `${conflicts.length} files are in more than one mod.`;
}

/**
 * The files that two or more mods of the active profile share, and a repair
 * for each file that the game does not have from the mod that wins it.
 * @param {{gameId: string, path: string}} ctx
 * @param {{nameOf: (id: string) => string, onTallies: (tallies: Map<string, string>) => void,
 *   hold: () => () => void, onRepaired: () => void|Promise<void>,
 *   onPending: () => void}} options `hold` runs before a repair, and the
 *   function that it returns runs after it
 * @returns {{element: HTMLElement, load: (profile: Object|null) => Promise<void>,
 *   destroy: () => void}}
 */
export function createConflicts(ctx, { nameOf, onTallies, hold, onRepaired, onPending }) {
  const section = element('section', 'modn-conflicts');
  section.dataset.testid = 'conflicts';
  const title = element('h3', 'modn-conflicts__title', 'File conflicts');
  title.id = 'modn-conflicts-title';
  title.tabIndex = -1;
  section.setAttribute('aria-labelledby', title.id);
  const intro = element('p', 'modn-muted', INTRO);
  const status = element('p', 'modn-status');
  status.setAttribute('role', 'status');
  status.dataset.testid = 'conflicts-status';
  const broken = element('div', 'modn-conflicts__repair');
  broken.dataset.testid = 'conflicts-broken';
  const problem = element('p');
  const repair = element('button', 'modn-button', 'Repair');
  repair.type = 'button';
  repair.dataset.testid = 'conflicts-repair';
  broken.append(problem, repair);
  const list = element('ul', 'modn-conflicts__list');
  list.setAttribute('aria-labelledby', title.id);
  section.append(title, intro, status, broken, list);
  section.hidden = true;

  let name = '';
  let drawn = '';
  let latest = 0;
  let destroyed = false;

  function say(message, isError = false) {
    status.textContent = message;
    status.classList.toggle('modn-status--error', isError);
  }

  function draw(conflicts) {
    const wrong = conflicts.filter((conflict) => !conflict.consistent).length;
    intro.hidden = conflicts.length === 0;
    broken.hidden = wrong === 0;
    problem.textContent =
      wrong === 1
        ? '1 file in the game is not from the mod that wins it.'
        : `${wrong} files in the game are not from the mod that wins them.`;
    onTallies(talliesOf(conflicts));
    const pairs = pairsOf(conflicts).map(({ winner, loser, files: shared }) => [
      `${nameOf(winner)} wins over ${nameOf(loser)}`,
      shared,
    ]);
    const look = JSON.stringify(pairs);
    if (look !== drawn) {
      drawn = look;
      list.replaceChildren(...pairs.map(([label, shared]) => conflictPair(label, shared, nameOf)));
    }
  }

  function fail(before, error) {
    say(`${before}${messageFor(error)}`, true);
    if (error?.code === 'PENDING_TRANSACTION') {
      onPending();
    }
  }

  async function load(profile) {
    const turn = ++latest;
    section.hidden = (profile?.packages.length ?? 0) < 2;
    name = profile?.name ?? '';
    if (section.hidden) {
      return;
    }
    if (status.textContent === '') {
      say('Reading the shared files…');
    }
    try {
      const conflicts = (await listConflicts(ctx))?.conflicts ?? [];
      if (!destroyed && turn === latest) {
        draw(conflicts);
        say(summaryOf(conflicts));
      }
    } catch (error) {
      if (!destroyed && turn === latest) {
        draw([]);
        intro.hidden = false;
        fail('The shared files did not load. ', error);
      }
    }
  }

  repair.addEventListener('click', async () => {
    const hadFocus = document.activeElement === repair;
    latest += 1;
    const release = hold();
    repair.disabled = true;
    say('Repairing the files…');
    try {
      await applyProfile({ ...ctx, name });
      showToast('Files repaired');
      if (!destroyed) {
        title.focus();
        await onRepaired();
      }
    } catch (error) {
      if (!destroyed) {
        fail('', error);
      }
    } finally {
      release();
      repair.disabled = false;
      if (hadFocus && document.activeElement === document.body) {
        repair.focus();
      }
    }
  });

  return {
    element: section,
    load,
    destroy() {
      destroyed = true;
    },
  };
}
