import { renderAsk } from '../library/ask.js';
import { createOperationRuntime, isOperationActive } from '../operation-runtime.js';
import { openPrompt } from '../prompt.js';
import { element } from './dom.js';

function busyText(state, busy) {
  switch (state.name) {
    case 'preparing':
      return `${busy}…`;
    case 'running':
      return state.detail ? `${busy}… ${state.detail}` : `${busy}…`;
    case 'cancelling':
      return 'Cancelling…';
    case 'finishing':
      return 'Finishing...';
    default:
      return '';
  }
}

/**
 * @typedef {{
 *   onInstall: (approvals: {native: boolean, executables: string[]},
 *     run: {runId: string}) => Promise<*>,
 *   onDismiss: () => void, onDone: () => void|Promise<void>,
 *   onStale?: () => void|Promise<void>,
 *   launchUndo?: ((operationId: string) => void)|null}} ReviewActions
 */

/**
 * A protected review with one main button and Cancel. The main button commits
 * the reviewed plan in Rust; an approval refusal opens the protected approval
 * ask and resends with the granted approvals. Declining keeps the previous
 * approvals. A stale plan (`PLAN_STALE`) hands back through `onStale` so the
 * caller can plan and review again. `close` stops an install that has not
 * started its write; a started write runs to its end.
 * @param {{title: string, label: string, busy?: string, testId: string,
 *   status: HTMLElement, content: HTMLElement[], approval: Object,
 *   blocked?: boolean} & ReviewActions} options `approval` holds the
 *   `uncovered` approvals that the shown plan needs
 * @returns {{element: HTMLElement, close: () => void}}
 */
export function openReview({
  title,
  label,
  busy = 'Installing',
  testId,
  status,
  content,
  approval,
  blocked = false,
  onInstall,
  onDismiss,
  onDone,
  onStale = null,
  launchUndo = null,
}) {
  const section = element('section', 'modn-review');
  section.setAttribute('data-modn-protected', 'install-review');
  const summary = element('h2', 'modn-review__summary', title);
  const body = element('div', 'modn-review__body');
  status.setAttribute('role', 'status');
  status.dataset.testid = `${testId}-status`;
  body.append(...content);

  const install = element('button', 'modn-review__close', label);
  install.type = 'button';
  install.dataset.testid = `${testId}-install`;
  install.disabled = blocked;
  install.autofocus = true;
  const cancel = element('button', 'modn-review__close', 'Cancel');
  cancel.type = 'button';
  cancel.dataset.testid = `${testId}-close`;
  section.append(summary, body, install, cancel);

  let approvals = { native: false, executables: [] };
  let committed = false;
  let closed = false;
  let skipDismiss = false;
  let closeCurrent = () => {};

  function fail(message) {
    status.textContent = message;
    status.classList.add('modn-review__status--error');
  }

  function render(state) {
    install.disabled = blocked || state.name !== 'idle';
    cancel.disabled = state.name !== 'idle' && state.name !== 'running';
    const text = busyText(state, busy);
    if (text) {
      status.classList.remove('modn-review__status--error');
      status.textContent = text;
    }
  }

  function show() {
    closeCurrent = openPrompt(section, {
      label: title,
      onDismiss: () => {
        if (skipDismiss) {
          return;
        }
        if (isOperationActive(runtime.state().name)) {
          show();
          return;
        }
        onDismiss();
      },
    });
  }

  const runtime = createOperationRuntime({
    label,
    action: label,
    ask: true,
    plan: async () => ({ approval }),
    run: (request) => {
      approvals = request.approvals;
      return onInstall(request.approvals, { runId: request.runId });
    },
    render,
    notify: fail,
    openAsk: (added, onAllow, onDecline) => {
      if (closed) {
        return null;
      }
      skipDismiss = true;
      const closeAsk = renderAsk(
        added,
        () => {
          show();
          onAllow();
        },
        () => {
          show();
          onDecline();
        },
      );
      skipDismiss = false;
      return closeAsk;
    },
    launchUndo,
    offerUndo: Boolean(launchUndo),
    onCommitted: () => {
      committed = true;
      closeCurrent();
    },
    onSettled: () => (committed ? onDone() : undefined),
    onBlocked: (reason, code) => {
      if (code === 'PLAN_STALE' && onStale) {
        closeCurrent();
        void onStale();
        return;
      }
      runtime.reset();
      fail(reason);
    },
    onDeclined: () => fail('Approval declined. Nothing changed.'),
  });

  cancel.addEventListener('click', () => {
    if (runtime.state().name === 'running') {
      void runtime.cancel();
      return;
    }
    closeCurrent();
    onDismiss();
  });

  install.addEventListener('click', () => {
    void runtime.start({ approvals });
  });

  show();
  return {
    element: section,
    close: () => {
      closed = true;
      const { name, writeStarted } = runtime.state();
      if (name === 'asking' || !writeStarted) {
        runtime.destroy();
      }
      closeCurrent();
    },
  };
}
