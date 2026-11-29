import { closePrompt, openPrompt } from '../prompt.js';

function line(className, text) {
  const node = document.createElement('p');
  node.className = className;
  node.textContent = text;
  return node;
}

/**
 * Shows the approval ask in the protected prompt layer.
 * Closing the prompt without an answer declines.
 * @param {{native: boolean, executables: string[]}} permissions
 * @param {() => void} onAllow
 * @param {() => void} onDecline
 * @returns {() => void} closes the ask if it is still shown
 */
export function renderAsk(permissions, onAllow, onDecline) {
  const ask = document.createElement('div');
  ask.className = 'modn-approval';
  ask.setAttribute('data-modn-protected', 'approval');
  ask.setAttribute('role', 'group');
  ask.setAttribute('aria-label', 'Approval request');
  ask.append(line('modn-approval__question', 'This change needs your approval.'));
  if (permissions.native) {
    ask.append(line('modn-approval__question', 'Allow native code through the native injector.'));
  }
  if (permissions.executables.length > 0) {
    ask.append(line('modn-approval__question', 'Allow these executables:'));
    const list = document.createElement('ul');
    list.className = 'modn-approval__list';
    for (const path of permissions.executables) {
      const item = document.createElement('li');
      item.className = 'modn-approval__path';
      item.textContent = path;
      list.append(item);
    }
    ask.append(list);
  }
  const actions = document.createElement('div');
  actions.className = 'modn-approval__actions';
  const allow = document.createElement('button');
  allow.type = 'button';
  allow.className = 'modn-approval__button';
  allow.textContent = 'Allow';
  allow.dataset.testid = 'ask-allow';
  const decline = document.createElement('button');
  decline.type = 'button';
  decline.className = 'modn-approval__button modn-approval__button--quiet';
  decline.textContent = 'Decline';
  decline.dataset.testid = 'ask-decline';
  allow.addEventListener('click', () => {
    closePrompt();
    onAllow();
  });
  decline.addEventListener('click', () => {
    closePrompt();
    onDecline();
  });
  actions.append(allow, decline);
  ask.append(actions);
  return openPrompt(ask, { label: 'Approval request', onDismiss: onDecline });
}
