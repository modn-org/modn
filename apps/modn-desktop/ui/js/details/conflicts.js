import { listConflicts } from '../api.js';
import { conflictPair, pairsOf } from '../library/conflicts.js';
import { packageNames } from '../library/package-names.js';
import { pageHref } from '../library/pages.js';
import { messageFor } from '../messages.js';
import { element } from './dom.js';

/**
 * The files that an installed mod shares with other mods of the active
 * profile. The section stays hidden for a mod that shares no file.
 * @param {{gameId: string, path: string}} ctx
 * @returns {{element: HTMLElement, show: (packageId: string|null) => Promise<void>}}
 */
export function createSharedFiles(ctx) {
  const section = element('section', 'modn-conflicts');
  section.dataset.testid = 'shared-files';
  const title = element('h2', 'modn-conflicts__title', 'Shared with other mods');
  title.id = 'modn-shared-files-title';
  section.setAttribute('aria-labelledby', title.id);
  const status = element('p', 'modn-status modn-status--error');
  status.setAttribute('role', 'status');
  const list = element('ul', 'modn-conflicts__list');
  list.setAttribute('aria-labelledby', title.id);
  const order = element('a', 'modn-link', 'Change the priority order');
  order.href = pageHref(ctx, 'profiles');
  section.append(title, status, list, order);
  section.hidden = true;
  let latest = 0;

  async function read(packageId) {
    const conflicts = (await listConflicts(ctx))?.conflicts ?? [];
    const pairs = pairsOf(conflicts).filter(
      ({ winner, loser }) => winner === packageId || loser === packageId,
    );
    const names = pairs.length > 0 ? await packageNames(ctx).catch(() => new Map()) : new Map();
    const nameOf = (id) => names.get(id) || id;
    return pairs.map(({ winner, loser, files }) =>
      conflictPair(
        winner === packageId ? `Wins over ${nameOf(loser)}` : `Loses to ${nameOf(winner)}`,
        files,
        nameOf,
      ),
    );
  }

  return {
    element: section,
    async show(packageId) {
      const turn = ++latest;
      let pairs = [];
      let problem = '';
      if (packageId) {
        try {
          pairs = await read(packageId);
        } catch (error) {
          problem = `The shared files did not load. ${messageFor(error)}`;
        }
      }
      if (turn === latest) {
        status.textContent = problem;
        list.replaceChildren(...pairs);
        section.hidden = pairs.length === 0 && problem === '';
      }
    },
  };
}
