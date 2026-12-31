import { viewOf } from './op-button-view.js';
import { createOperationRuntime, isOperationActive } from './operation-runtime.js';

export { isOperationActive };

/**
 * Creates a one-click operation button with cancel, progress, Finishing...,
 * blocked reasons and a remembered approval ask. Mod details reuses it.
 *
 * @param {{label: string, action: string, run: Function, prepare?: Function,
 *   plan?: Function, ask?: boolean, runUndo?: Function, launchUndo?: Function,
 *   onDone?: Function, onSettled?: Function, onError?: Function, onBlocked?: Function,
 *   onDeclined?: Function, onStateChange?: Function, testId?: string,
 *   ariaLabel?: string, disabled?: boolean}} options
 * @returns {{element: HTMLElement, button: HTMLButtonElement, start: Function,
 *   setBlocked: Function, setExternalDisabled: Function, reset: Function,
 *   cancel: Function, destroy: Function}}
 */
export function createOperationButton(options) {
  const { label, testId = 'op-button', ariaLabel = label } = options;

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

  function render(state) {
    const view = viewOf(state, ariaLabel);
    button.dataset.state = state.name;
    button.disabled = view.disabled;
    caption.textContent = view.text;
    progress.hidden = view.progressHidden;
    if (view.title) button.title = view.title;
    else button.removeAttribute('title');
    button.setAttribute('aria-label', view.ariaLabel);
    bar.style.setProperty('--op-progress', `${Math.min(100, Math.max(0, view.percent))}%`);
  }

  const runtime = createOperationRuntime({ ...options, render });
  render(runtime.state());

  button.addEventListener('click', () => {
    const { name } = runtime.state();
    if (name === 'running') {
      void runtime.cancel();
    } else if (name === 'idle') {
      void runtime.start();
    }
  });

  return {
    element: wrapper,
    button,
    start: runtime.start,
    setBlocked: runtime.setBlocked,
    setExternalDisabled: runtime.setExternalDisabled,
    reset: runtime.reset,
    cancel: runtime.cancel,
    destroy() {
      runtime.destroy();
      wrapper.remove();
    },
  };
}
