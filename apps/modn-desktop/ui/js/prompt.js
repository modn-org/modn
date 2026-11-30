const LAYER_ID = 'modn-prompt';

let layer = null;
let current = null;

function hide(node) {
  if (typeof node.close === 'function' && node.open) {
    node.close();
  } else {
    node.open = false;
  }
}

function show(node) {
  if (node.open) {
    return;
  }
  if (typeof node.showModal === 'function') {
    node.showModal();
  } else {
    node.open = true;
  }
}

function dismissCurrent() {
  const active = current;
  current = null;
  if (active && active.onDismiss) {
    active.onDismiss();
  }
}

function promptLayer() {
  if (layer && layer.isConnected) {
    return layer;
  }
  layer = document.createElement('dialog');
  layer.className = 'modn-prompt';
  layer.id = LAYER_ID;
  layer.dataset.testid = 'prompt';
  layer.addEventListener('close', () => {
    if (layer.open) {
      return;
    }
    layer.replaceChildren();
    dismissCurrent();
  });
  document.body.append(layer);
  return layer;
}

/**
 * Shows one protected prompt in the modal layer outside `.modn-app`.
 * A new prompt dismisses the one it replaces.
 * @param {HTMLElement} content a `[data-modn-protected]` region
 * @param {{label: string, onDismiss?: (() => void)|null}} options
 *   `onDismiss` runs when the reader closes the prompt without answering it.
 * @returns {() => void} closes this prompt if it is still the one shown
 */
export function openPrompt(content, { label, onDismiss = null }) {
  const node = promptLayer();
  dismissCurrent();
  const entry = { content, onDismiss };
  current = entry;
  node.setAttribute('aria-label', label);
  node.replaceChildren(content);
  show(node);
  return () => {
    if (current === entry) {
      closePrompt();
    }
  };
}

/** Closes the shown prompt without running its dismiss callback. */
export function closePrompt() {
  current = null;
  if (!layer) {
    return;
  }
  layer.replaceChildren();
  hide(layer);
}
