import { planProfileSwitch, switchProfile } from '../api.js';
import { messageFor } from '../messages.js';
import { createOperationButton } from '../op-button.js';
import { showToast } from '../toast.js';
import { element } from './dom.js';
import { packageNames } from './package-names.js';

const LISTED = 8;
const LOSS =
  ', and the switch takes their files away. To get the files back later, uninstall these mods, switch back, and then install them again.';

function countOf(count, noun) {
  return `${count} ${noun}${count === 1 ? '' : 's'}`;
}

function modLine(verb, ids, names, result = '') {
  if (ids.length === 0) {
    return null;
  }
  const shown = ids
    .map((id) => names.get(id) || id)
    .sort((one, other) => one.localeCompare(other))
    .slice(0, LISTED);
  const rest = ids.length - shown.length;
  const text = rest > 0 ? `${shown.join(', ')} and ${rest} more` : shown.join(', ');
  return element('p', undefined, `${verb} ${countOf(ids.length, 'mod')}: ${text}${result}`);
}

function changeLine(plan) {
  const parts = [];
  if (plan.write.length > 0) {
    parts.push(`writes ${countOf(plan.write.length, 'file')}`);
  }
  if (plan.remove.length > 0) {
    parts.push(`removes ${countOf(plan.remove.length, 'file')}`);
  }
  const text = parts.length > 0 ? `The switch ${parts.join(' and ')}.` : 'No game file changes.';
  return element('p', 'modn-muted', text);
}

/**
 * The review of one profile switch: the mods that enter and leave, the number
 * of changed files, and the button that switches.
 * @param {{gameId: string, path: string}} ctx
 * @param {string} name
 * @param {{onSettled: () => void|Promise<void>, onClose: () => void,
 *   onSwitchBack: (from: string) => void, onPending: () => void,
 *   whenFree: () => Promise<void>|null}} options `whenFree` answers null when
 *   nothing holds the review. After its promise, `load` ran again when the
 *   review still applies
 * @returns {{element: HTMLElement, title: HTMLElement, isBusy: () => boolean,
 *   start: () => void, hold: () => void, load: () => Promise<boolean>,
 *   destroy: () => void}}
 *   `hold` stops a switch with an old plan until `load`. `load` reads the plan,
 *   also again, and answers whether the switch can run
 */
export function createSwitchReview(ctx, name, options) {
  const panel = element('section', 'modn-profiles__review');
  panel.dataset.testid = 'profile-review';
  const title = element('h4', 'modn-profiles__review-title', `Switch to ${name}`);
  title.tabIndex = -1;
  panel.setAttribute('aria-label', `Switch to ${name}`);
  const facts = element('div', 'modn-profiles__facts');
  facts.setAttribute('role', 'status');
  facts.append(element('p', 'modn-muted', 'Comparing the profiles…'));
  let from = '';
  let busy = false;
  const showError = (message) =>
    facts.replaceChildren(element('p', 'modn-status modn-status--error', message));
  const operation = createOperationButton({
    label: `Switch to ${name}`,
    action: 'Switch',
    testId: 'profile-switch-run',
    disabled: true,
    run: ({ runId }) => switchProfile({ ...ctx, name, runId }),
    onDone: () => {
      showToast(`Switched to ${name}`, {
        actionLabel: 'Switch back',
        onAction: () => options.onSwitchBack(from),
        actionTestId: 'toast-switch-back',
      });
      options.onClose();
    },
    onStateChange: (state) => {
      busy = state !== 'idle' && state !== 'blocked';
      cancel.disabled = busy;
      if (!busy && options.whenFree()) {
        hold();
      }
    },
    onSettled: options.onSettled,
    onError: showError,
    onBlocked: (reason, code) => {
      showError(reason);
      if (code === 'PENDING_TRANSACTION') {
        options.onPending();
        options.onClose();
      }
    },
  });
  const cancel = element('button', 'modn-button modn-button--quiet', 'Not now');
  cancel.type = 'button';
  cancel.dataset.testid = 'profile-switch-cancel';
  cancel.addEventListener('click', options.onClose);
  const actions = element('div', 'modn-actions');
  actions.append(operation.element, cancel);
  panel.append(
    title,
    facts,
    element('p', 'modn-muted', 'A switch has no undo. Switch back to return to the earlier profile.'),
    actions,
  );

  let turn = 0;
  let answer = null;
  let hadFocus = false;

  function hold() {
    hadFocus ||= document.activeElement === operation.button;
    operation.reset();
    operation.setExternalDisabled(true);
  }

  function load() {
    turn += 1;
    answer = compare(turn);
    return answer;
  }

  async function read() {
    try {
      const [plan, names] = await Promise.all([
        planProfileSwitch({ ...ctx, name }),
        packageNames(ctx),
      ]);
      return { plan, names };
    } catch (error) {
      return { error };
    }
  }

  async function compare(mine) {
    hold();
    const { plan, names, error } = await read();
    const free = options.whenFree();
    if (free) {
      await free;
    }
    if (free || mine !== turn) {
      return mine !== turn && answer;
    }
    if (error) {
      showError(messageFor(error));
      if (error.code === 'PENDING_TRANSACTION') {
        options.onPending();
      }
      return false;
    }
    from = plan.from;
    facts.replaceChildren(
      ...[
        modLine('Turns on', plan.entering, names),
        modLine('Turns off', plan.leaving, names),
        modLine('Modn has no archive of', plan.unrestorable, names, LOSS),
        changeLine(plan),
      ].filter(Boolean),
    );
    operation.setExternalDisabled(false);
    if (hadFocus && document.activeElement === document.body) {
      operation.button.focus();
    }
    hadFocus = false;
    return true;
  }

  return {
    element: panel,
    title,
    isBusy: () => busy,
    start: operation.start,
    hold,
    load,
    destroy: operation.destroy,
  };
}
