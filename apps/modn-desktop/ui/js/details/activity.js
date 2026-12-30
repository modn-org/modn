import { createUndoLauncher } from '../library/tile.js';
import { isOperationActive } from '../operation-runtime.js';
import { showToast } from '../toast.js';
import { element } from './dom.js';
import { undoHooks } from './history.js';

/**
 * Follows the operations of one mod page. A page shows a finished write with
 * a reload, but a reload removes every button. So it waits while another
 * operation still needs its progress, its Cancel or its approval question.
 * The activity stays when the page reloads, because an Undo from a toast
 * belongs to a button that the reload removed.
 * @param {{gameId: string}} ctx
 */
export function createActivity({ gameId }) {
  const running = new Set();
  const asks = new Map();
  const undoHost = element('div', 'modn-actions');
  const hooks = undoHooks(gameId);
  const launchUndo = createUndoLauncher({ ...hooks, host: undoHost, follow });
  let page = null;
  let missed = false;

  function reload() {
    missed = false;
    return page.reload();
  }

  function settled(owner = null) {
    missed = [...running].some((other) => other !== owner);
    return missed ? undefined : reload();
  }

  function follow(close = null) {
    const owner = {};
    const home = page;
    return {
      ...hooks,
      launchUndo,
      onStateChange(name) {
        if (isOperationActive(name)) {
          running.add(owner);
        } else {
          running.delete(owner);
        }
        if (name === 'asking' && close) {
          asks.set(owner, close);
        } else {
          asks.delete(owner);
        }
        page.onChange(running.size > 0, page === home);
        if (missed && running.size === 0) {
          void reload();
        }
      },
      onSettled: () => settled(owner),
      onBlocked(reason) {
        if (page !== home) {
          showToast(reason);
        }
      },
    };
  }

  return {
    /** Holds the running Undo of a toast. */
    element: undoHost,
    /**
     * @param {{reload: () => Promise<Object>,
     *   onChange: (busy: boolean, isOwn: boolean) => void}} next `isOwn` tells
     *   an operation of this drawing from one that the page before it started
     */
    show(next) {
      page = next;
    },
    isBusy: () => running.size > 0,
    /**
     * Gives the hooks of one operation button. `close` ends the button and its
     * open question when the user leaves.
     */
    follow,
    /** Closes the open questions when the user leaves. */
    leave: () => asks.forEach((close) => close()),
    /** Reloads after a write that is not an operation, such as a pin. */
    settled: () => settled(),
  };
}
