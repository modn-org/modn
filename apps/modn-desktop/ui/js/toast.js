const TOAST_TIMEOUT = 8000;

/**
 * Shows a status toast for eight seconds, or until the user answers it when
 * `lasting` is set.
 * @param {string} message
 * @param {{actionLabel?: string, onAction?: () => void, actionTestId?: string, lasting?: boolean}} [options]
 */
export function showToast(
  message,
  { actionLabel, onAction, actionTestId = 'toast-action', lasting = false } = {},
) {
  let host = document.getElementById('modn-toasts');
  if (!host) {
    host = document.createElement('div');
    host.id = 'modn-toasts';
    host.className = 'modn-toasts';
    host.setAttribute('aria-live', 'polite');
    document.body.append(host);
  }
  const toast = document.createElement('div');
  toast.className = 'modn-toast';
  toast.setAttribute('role', 'status');
  toast.dataset.testid = 'toast';
  const text = document.createElement('span');
  text.className = 'modn-toast__message';
  text.textContent = message;
  toast.append(text);
  const timeout = lasting ? null : window.setTimeout(() => toast.remove(), TOAST_TIMEOUT);
  function addAction(label, testId, answer) {
    const action = document.createElement('button');
    action.type = 'button';
    action.className = 'modn-toast__action';
    action.textContent = label;
    action.dataset.testid = testId;
    action.addEventListener('click', () => {
      window.clearTimeout(timeout);
      toast.remove();
      answer();
    });
    toast.append(action);
  }
  if (actionLabel && onAction) {
    addAction(actionLabel, actionTestId, onAction);
  }
  if (lasting) {
    addAction('Not now', 'toast-dismiss', () => {});
  }
  host.append(toast);
}

/**
 * Shows a toast that offers Undo.
 * @param {string} message
 * @param {() => void} onUndo
 */
export function showUndoToast(message, onUndo) {
  showToast(message, { actionLabel: 'Undo', onAction: onUndo, actionTestId: 'toast-undo' });
}
