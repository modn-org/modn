import { cancelRun, newRunId, onProgress } from './api.js';
import { approvalsFrom } from './library/approvals.js';
import { renderAsk } from './library/ask.js';
import { operationIdOf } from './library/undo-target.js';
import { messageFor } from './messages.js';
import { viewOf } from './op-button-view.js';
import { showToast } from './toast.js';

const BLOCKED_CODES = new Set([
  'PLAN_BLOCKED', 'PLAN_STALE', 'CONFLICT', 'PACKAGE_NEEDED', 'PACKAGE_PINNED',
  'DEPENDENCY_MISSING', 'ALREADY_INSTALLED', 'ARCHIVE_INVALID', 'ARCHIVE_REQUIRED',
  'DIGEST_MISMATCH', 'MOD_NOT_FOUND', 'AMBIGUOUS_TARGET', 'PENDING_TRANSACTION',
]);

const NO_APPROVAL = { native: false, executables: [] };
const EMPTY_APPROVAL_TOAST = 'Modn could not read the approval request. Run the operation again.';
const ACTIVE_STATES = new Set([
  'preparing', 'running', 'cancelling', 'finishing', 'asking', 'settling',
]);

function discardProgressListener(off) {
  if (typeof off !== 'function') {
    return;
  }
  try {
    off();
  } catch {
    return;
  }
}

function mergeApprovals(previous, next) {
  return {
    native: previous.native === true || next.native === true,
    executables: [...new Set([...previous.executables, ...next.executables])],
  };
}

function codeOf(error) {
  if (error && typeof error === 'object') {
    const value = error.code ?? error.error;
    return typeof value === 'string' ? value : '';
  }
  return typeof error === 'string' ? error : '';
}

function showUndoToast(message, onUndo) {
  showToast(message, { actionLabel: 'Undo', onAction: onUndo });
  const host = document.getElementById('modn-toasts');
  const action = host && host.lastElementChild
    ? host.lastElementChild.querySelector('.modn-toast__action')
    : null;
  if (action) {
    action.dataset.testid = 'toast-undo';
  }
}

/**
 * Whether a state name belongs to an operation that is still in progress.
 * @param {string} name
 * @returns {boolean}
 */
export function isOperationActive(name) {
  return ACTIVE_STATES.has(name);
}

/**
 * Creates a one-click operation button with cancel, progress, Finishing...,
 * blocked reasons and a remembered approval ask. Mod details reuses it.
 *
 * @param {{label: string, action: string, run: Function, prepare?: Function,
 *   plan?: Function, ask?: boolean, runUndo?: Function, launchUndo?: Function,
 *   onSettled?: Function, onError?: Function, onBlocked?: Function,
 *   onDeclined?: Function, onStateChange?: Function, testId?: string,
 *   ariaLabel?: string, disabled?: boolean}} options
 * @returns {{element: HTMLElement, button: HTMLButtonElement, start: Function,
 *   setBlocked: Function, setExternalDisabled: Function, reset: Function,
 *   destroy: Function}}
 */
export function createOperationButton(options) {
  const {
    label,
    action,
    run,
    prepare = null,
    plan = null,
    ask = false,
    runUndo = null,
    launchUndo = null,
    onSettled = null,
    onError = null,
    onBlocked = null,
    onDeclined = null,
    onStateChange = null,
    testId = 'op-button',
    ariaLabel = label,
    disabled = false,
  } = options;

  const wrapper = document.createElement('span');
  wrapper.className = 'modn-op';
  const button = document.createElement('button');
  button.type = 'button';
  button.className = 'modn-button modn-op__button';
  button.dataset.testid = testId;
  button.setAttribute('aria-label', ariaLabel);
  const caption = document.createElement('span');
  caption.textContent = label;
  const progress = document.createElement('span');
  progress.className = 'modn-op__progress';
  progress.setAttribute('aria-hidden', 'true');
  const bar = document.createElement('span');
  bar.className = 'modn-op__bar';
  progress.append(bar);
  button.append(caption, progress);
  wrapper.append(button);

  let state = {
    name: 'idle', externalDisabled: disabled, idleLabel: label, actionLabel: action,
    reason: '', detail: '', percent: 0, runId: null, active: null, params: {},
    approvals: { ...NO_APPROVAL }, writeStarted: false,
  };
  let generation = 0;
  let unlisten = null;
  let closeAsk = null;

  function dismissAsk() {
    const close = closeAsk;
    closeAsk = null;
    if (close) {
      close();
    }
  }

  function stopListening() {
    if (!unlisten) {
      return;
    }
    const off = unlisten;
    unlisten = null;
    discardProgressListener(off);
  }

  function setProgress(percent) {
    bar.style.setProperty('--op-progress', `${Math.min(100, Math.max(0, percent))}%`);
  }

  function render() {
    const view = viewOf(state, ariaLabel);
    button.dataset.state = state.name;
    button.disabled = view.disabled;
    caption.textContent = view.text;
    progress.hidden = view.progressHidden;
    if (view.title) button.title = view.title;
    else button.removeAttribute('title');
    button.setAttribute('aria-label', view.ariaLabel);
    setProgress(view.percent);
  }

  function transition(event) {
    const previous = state.name;
    switch (event.type) {
      case 'START':
        if (previous !== 'idle' && previous !== 'asking') return false;
        state = { ...state, name: 'preparing', runId: event.runId, active: event.active, params: {},
          approvals: { ...NO_APPROVAL }, detail: '', percent: 0, reason: '', writeStarted: false };
        break;
      case 'PREPARED':
        if (previous !== 'preparing') return false;
        state = { ...state, name: 'running', params: event.params, approvals: event.approvals };
        break;
      case 'PREPARE_CANCELLED':
        if (previous !== 'preparing') return false;
        state = { ...state, name: 'idle', runId: null, active: null };
        break;
      case 'WRITE_STARTED':
        if (previous !== 'running') return false;
        state = { ...state, writeStarted: true };
        break;
      case 'PROGRESS':
        if (event.phase === 'commit') {
          if (previous !== 'running' && previous !== 'cancelling') return false;
          state = { ...state, name: 'finishing', detail: '', percent: 100 };
          break;
        }
        if (previous !== 'running') return false;
        if (event.phase === 'download' && event.bytes !== null && event.total !== null && event.total > 0) {
          const percent = Math.round((event.bytes / event.total) * 100);
          state = { ...state, percent, detail: `${percent} %` };
        } else if (event.phase) {
          state = { ...state, detail: event.phase };
        } else {
          return false;
        }
        break;
      case 'CANCEL':
        if (previous !== 'running') return false;
        state = { ...state, name: 'cancelling' };
        break;
      case 'CANCEL_FAILED':
        if (previous !== 'cancelling') return false;
        state = { ...state, name: 'running', detail: '' };
        break;
      case 'SETTLE':
        if (previous !== 'preparing' && previous !== 'running' && previous !== 'cancelling'
          && previous !== 'finishing' && previous !== 'asking' && previous !== 'settling') return false;
        state = { ...state, name: 'settling', runId: null, detail: '', percent: 0 };
        break;
      case 'SETTLED':
        if (previous !== 'settling') return false;
        state = { ...state, name: 'idle', active: null, params: {}, writeStarted: false };
        break;
      case 'ASK':
        if (previous !== 'running' && previous !== 'cancelling' && previous !== 'finishing') return false;
        state = { ...state, name: 'asking', runId: null, approvals: event.approvals, detail: '', percent: 0 };
        break;
      case 'DECLINE':
        if (previous !== 'asking') return false;
        state = { ...state, name: 'idle', runId: null, active: null, params: {}, writeStarted: false };
        break;
      case 'BLOCKED':
        if (previous === 'destroyed') return false;
        state = { ...state, name: 'blocked', runId: null, reason: event.reason, detail: '', percent: 0, writeStarted: false };
        break;
      case 'RESET':
        if (previous === 'destroyed') return false;
        state = { ...state, name: 'idle', runId: null, active: null, params: {}, approvals: { ...NO_APPROVAL },
          reason: '', detail: '', percent: 0, writeStarted: false };
        break;
      case 'EXTERNAL_DISABLED':
        state = { ...state, externalDisabled: event.flag };
        break;
      case 'DESTROY':
        state = { ...state, name: 'destroyed', runId: null, active: null, detail: '', percent: 0, writeStarted: false };
        break;
      default:
        return false;
    }
    render();
    if (previous !== state.name && onStateChange) {
      onStateChange(state.name);
    }
    return true;
  }

  function handleEvent(id, event) {
    if (state.runId !== id) {
      return;
    }
    const phase = event && typeof event.phase === 'string' ? event.phase : '';
    const bytes = event && Number.isFinite(event.bytes) ? event.bytes : null;
    const total = event && Number.isFinite(event.total) ? event.total : null;
    transition({ type: 'PROGRESS', phase, bytes, total });
  }

  async function requestCancel() {
    if (state.name !== 'running' || !state.runId) {
      return;
    }
    const id = state.runId;
    const writeStarted = state.writeStarted;
    if (!transition({ type: 'CANCEL' })) {
      return;
    }
    if (!writeStarted) {
      return;
    }
    try {
      await cancelRun({ runId: id });
    } catch {
      if (id === state.runId && state.name === 'cancelling') {
        transition({ type: 'CANCEL_FAILED' });
      }
    }
  }

  function finishSettling(generationAtStart) {
    if (generationAtStart !== generation || state.name !== 'settling') return false;
    transition({ type: 'SETTLED' });
    return true;
  }

  async function settle(generationAtStart) {
    if (!transition({ type: 'SETTLE' })) return false;
    try {
      if (onSettled) await onSettled();
    } catch {
      return finishSettling(generationAtStart);
    }
    return finishSettling(generationAtStart);
  }

  async function undoLatest(operationId) {
    if (!runUndo || state.name !== 'idle' || !operationId) return;
    await start({ run: runUndo, label: 'Undo', action: 'Undo', operationId, params: {}, approvals: { ...NO_APPROVAL } });
  }

  async function handleFailure(error, active, generationAtStart) {
    const code = codeOf(error);
    if (code === 'CANCELLED') {
      if (!(await settle(generationAtStart))) return;
      showToast('Cancelled. Nothing changed.');
      return;
    }
    if (code === 'BACKEND_OUTPUT_TRUNCATED_AFTER_COMMIT') {
      if (!(await settle(generationAtStart))) return;
      showToast(messageFor(code));
      return;
    }
    if (code === 'APPROVAL_REQUIRED' || code === 'NATIVE_INJECTOR_NOT_ALLOWED') {
      const previous = state.approvals;
      const refused = await approvalsFrom(error, code, ask && !active.operationId ? plan : null);
      if (generationAtStart !== generation || state.name === 'destroyed') {
        return;
      }
      const added = {
        native: refused.native && !previous.native,
        executables: refused.executables.filter((path) => !previous.executables.includes(path)),
      };
      const merged = mergeApprovals(previous, refused);
      if (!ask) {
        transition({ type: 'RESET' });
        showToast(messageFor(error));
        return;
      }
      if (added.native || added.executables.length > 0) {
        const granted = { native: merged.native, executables: [...merged.executables] };
        transition({ type: 'ASK', approvals: merged });
        closeAsk = renderAsk(
          added,
          () => {
            void start({
              run: active.run,
              label: active.idleLabel,
              action: active.actionLabel,
              operationId: active.operationId,
              params: state.params,
              approvals: granted,
            });
          },
          () => {
            dismissAsk();
            transition({ type: 'DECLINE' });
            if (onDeclined) {
              onDeclined();
            }
          },
        );
        return;
      }
      transition({ type: 'RESET' });
      showToast(EMPTY_APPROVAL_TOAST);
      return;
    }
    if (BLOCKED_CODES.has(code)) {
      const reason = messageFor(code);
      transition({ type: 'BLOCKED', reason });
      if (onBlocked) {
        onBlocked(reason, code);
      }
      return;
    }
    if (state.name === 'settling') {
      transition({ type: 'SETTLED' });
    } else {
      await settle(generationAtStart);
    }
    showToast(messageFor(error));
    if (onError) {
      onError(messageFor(error));
    }
  }

  async function start(overrides = {}) {
    if (state.name !== 'idle' && state.name !== 'asking') {
      return;
    }
    dismissAsk();
    const active = {
      run: overrides.run || run,
      idleLabel: overrides.label || label,
      actionLabel: overrides.action || action,
      operationId: overrides.operationId,
    };
    const id = newRunId();
    const generationAtStart = ++generation;
    transition({ type: 'START', runId: id, active });
    try {
      let params = overrides.params;
      if (params === undefined) {
        if (!prepare) {
          params = {};
        } else {
          params = await prepare();
          if (generationAtStart !== generation || state.name !== 'preparing') {
            return;
          }
          if (params === null) {
            transition({ type: 'PREPARE_CANCELLED' });
            return;
          }
        }
      }
      const granted = overrides.approvals ? { ...overrides.approvals } : { ...NO_APPROVAL };
      transition({ type: 'PREPARED', params, approvals: granted });
      const off = await onProgress(id, (event) => handleEvent(id, event));
      if (generationAtStart !== generation || state.name === 'destroyed') {
        discardProgressListener(off);
        return;
      }
      unlisten = off;
      if (state.name === 'cancelling') {
        if (await settle(generationAtStart)) {
          showToast('Cancelled. Nothing changed.');
        }
        return;
      }
      transition({ type: 'WRITE_STARTED' });
      const result = await active.run({
        runId: id,
        params,
        approvals: { ...state.approvals },
        operationId: active.operationId,
      });
      if (generationAtStart !== generation || state.name === 'destroyed') {
        return;
      }
      const committedId = operationIdOf(result);
      if (!(await settle(generationAtStart))) {
        return;
      }
      if (committedId) {
        showUndoToast(`${active.actionLabel} done`, () => {
          if (launchUndo) {
            launchUndo(committedId);
          } else {
            void undoLatest(committedId);
          }
        });
      } else {
        showToast(`${active.actionLabel} done`);
      }
    } catch (error) {
      if (generationAtStart !== generation || state.name === 'destroyed') {
        return;
      }
      await handleFailure(error, active, generationAtStart);
    } finally {
      if (state.runId === id) {
        state = { ...state, runId: null, writeStarted: false };
      }
      stopListening();
    }
  }

  button.addEventListener('click', () => {
    if (state.name === 'running') {
      void requestCancel();
    } else if (state.name === 'idle') {
      void start();
    }
  });

  render();

  return {
    element: wrapper,
    button,
    start,
    setBlocked(reason) {
      if (state.name === 'destroyed') return;
      dismissAsk();
      generation += 1;
      stopListening();
      transition({ type: 'BLOCKED', reason });
    },
    setExternalDisabled(flag) {
      if (state.name === 'destroyed') return;
      transition({ type: 'EXTERNAL_DISABLED', flag: Boolean(flag) });
    },
    reset() {
      if (state.name === 'destroyed') return;
      dismissAsk();
      generation += 1;
      stopListening();
      transition({ type: 'RESET' });
    },
    destroy() {
      if (state.name === 'destroyed') return;
      generation += 1;
      dismissAsk();
      stopListening();
      transition({ type: 'DESTROY' });
      wrapper.remove();
    },
  };
}
