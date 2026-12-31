import * as api from '../api.js';
import {
  applyAppearance,
  appearanceMode,
  onAppearanceChange,
  watchSystemTheme,
} from '../appearance.js';
import { messageFor } from '../messages.js';
import { element } from '../details/dom.js';
import {
  importAndRefresh,
  loadThemeForGame,
  selectAndApply,
  selectNoneAndApply,
} from './controller.js';
const PANEL_ID = 'modn-theme-panel';
function initialState() {
  return {
    game: null,
    generation: 0,
    open: false,
    themes: [],
    listDiagnostics: [],
    importDiagnostics: [],
    chosen: null,
    variant: '',
    current: { name: null, sourceLabel: null },
    appearance: appearanceMode(),
    appearanceMessage: null,
    appearancePending: false,
    unavailable: null,
    disabled: null,
    message: null,
    mutation: null,
  };
}
/**
 * Creates the control and appends it to `host`.
 * @param {HTMLElement} host
 * @param {{api?: Object, loadThemeForGame?: Function,
 *   selectAndApply?: Function, selectNoneAndApply?: Function,
 *   importAndRefresh?: Function}} [deps]
 * @returns {{element: HTMLElement, setGame: Function, setTheme: Function,
 *   isOpen: Function}}
 */
export function createThemePanel(host, deps = {}) {
  const client = deps.api || api;
  const load = deps.loadThemeForGame || loadThemeForGame;
  const select = deps.selectAndApply || selectAndApply;
  const selectNone = deps.selectNoneAndApply || selectNoneAndApply;
  const importTheme = deps.importAndRefresh || importAndRefresh;
  const state = initialState();
  let focusVariant = null;
  const root = element('div', 'modn-theme-control');
  const trigger = element('button', 'modn-button modn-button--quiet modn-theme-button', 'Theme');
  trigger.type = 'button';
  trigger.dataset.testid = 'theme-button';
  trigger.setAttribute('aria-expanded', 'false');
  trigger.setAttribute('aria-controls', PANEL_ID);
  const panel = element('section', 'modn-theme-panel');
  panel.id = PANEL_ID;
  panel.hidden = true;
  panel.setAttribute('aria-label', 'Theme and appearance');
  root.append(trigger, panel);
  if (host) {
    host.append(root);
  }
  function locked() {
    return state.mutation !== null;
  }
  function line(parent, className, text) {
    const node = element('p', className, text);
    parent.append(node);
    return node;
  }
  function diagnosticItem(diagnostic) {
    const rule = diagnostic.rule ? `${diagnostic.rule}: ` : '';
    return element('li', 'modn-theme-diagnostic', `${rule}${diagnostic.message || ''}`);
  }
  function setTheme(result) {
    if (!result || result.stale) {
      return;
    }
    if (result.unavailable) {
      state.unavailable = result.message || messageFor(null);
    } else {
      state.unavailable = null;
    }
    state.disabled = result.disabled || null;
    if (result.applied) {
      state.current = {
        name: result.name || null,
        sourceLabel: (result.source && result.source.label) || null,
      };
      state.variant = result.variant || '';
    } else if (!result.unavailable && !result.disabled) {
      state.current = { name: null, sourceLabel: null };
    }
    render();
  }
  async function refresh() {
    if (!state.game || state.disabled) {
      render();
      return;
    }
    const expected = state.generation;
    try {
      const answer = await client.listThemes(state.game);
      if (expected !== state.generation) {
        return;
      }
      state.themes = Array.isArray(answer.themes) ? answer.themes : [];
      state.listDiagnostics = Array.isArray(answer.diagnostics) ? answer.diagnostics : [];
      state.unavailable = null;
      if (!state.chosen || !state.themes.some((theme) => theme.id === state.chosen)) {
        const selected = state.themes.find((theme) => theme.selected);
        state.chosen = selected ? selected.id : null;
      }
    } catch (error) {
      if (expected !== state.generation) {
        return;
      }
      state.themes = [];
      state.unavailable = messageFor(error);
    }
    render();
  }
  function renderList() {
    const list = element('ul', 'modn-theme-list');
    list.dataset.testid = 'theme-list';
    for (const theme of state.themes) {
      const item = element('li', 'modn-theme-item');
      const picked = theme.id === state.chosen;
      const pick = element(
        'button',
        `modn-theme-pick${picked ? ' modn-theme-pick--chosen' : ''}`,
      );
      pick.type = 'button';
      pick.setAttribute('aria-pressed', String(picked));
      pick.disabled = locked();
      pick.setAttribute('aria-disabled', String(locked()));
      pick.append(element('span', 'modn-theme-name', theme.name || theme.id));
      const source = theme.source && theme.source.label ? theme.source.label : 'unknown source';
      pick.append(element('span', 'modn-theme-source', source));
      if (theme.selected) {
        pick.append(element('span', 'modn-theme-mark', 'Selected'));
      }
      pick.addEventListener('click', () => {
        state.chosen = theme.id;
        if (!picked) {
          state.variant = '';
        }
        state.importDiagnostics = [];
        render();
      });
      item.append(pick);
      list.append(item);
    }
    panel.append(list);
  }
  function renderVariants() {
    const theme = state.themes.find((entry) => entry.id === state.chosen);
    if (!theme) {
      return;
    }
    const field = element('div', 'modn-theme-variant');
    field.append(element('span', 'modn-theme-source', 'Variant'));
    const choices = Array.isArray(theme.variants) ? theme.variants : [];
    const active = choices.includes(state.variant) ? state.variant : '';
    const group = element('div', 'modn-theme-select');
    group.dataset.testid = 'theme-variant';
    group.setAttribute('role', 'group');
    group.setAttribute('aria-label', 'Variant');
    group.setAttribute('aria-disabled', String(locked()));
    const options = [['', 'No variant'], ...choices.map((name) => [name, name])];
    const buttons = [];
    for (const [value, label] of options) {
      const picked = active === value;
      const button = element(
        'button',
        `modn-button modn-theme-action${picked ? '' : ' modn-button--quiet'}`,
        label,
      );
      button.type = 'button';
      button.value = value;
      button.setAttribute('aria-pressed', String(picked));
      button.disabled = locked();
      button.setAttribute('aria-disabled', String(locked()));
      button.addEventListener('click', () => {
        focusVariant = value;
        state.variant = value;
        render();
      });
      buttons.push(button);
      group.append(button);
    }
    group.addEventListener('keydown', (event) => {
      if (locked() || buttons.length === 0) {
        return;
      }
      const index = buttons.indexOf(event.target);
      if (index === -1) {
        return;
      }
      let next = null;
      if (event.key === 'ArrowRight' || event.key === 'ArrowDown') {
        next = (index + 1) % buttons.length;
      } else if (event.key === 'ArrowLeft' || event.key === 'ArrowUp') {
        next = (index - 1 + buttons.length) % buttons.length;
      } else if (event.key === 'Home') {
        next = 0;
      } else if (event.key === 'End') {
        next = buttons.length - 1;
      }
      if (next !== null) {
        event.preventDefault();
        buttons[next].focus();
      }
    });
    field.append(group);
    panel.append(field);
    if (focusVariant !== null) {
      const target = buttons.find((button) => button.value === focusVariant);
      focusVariant = null;
      if (target) {
        target.focus();
      }
    }
  }
  function startMutation(operation) {
    if (state.mutation) {
      return;
    }
    const expected = state.generation;
    state.mutation = { gen: expected };
    state.message = null;
    render();
    void (async () => {
      try {
        await operation(expected);
      } catch (error) {
        if (expected === state.generation) {
          state.message = messageFor(error);
          render();
        }
      } finally {
        if (state.mutation?.gen === expected) {
          state.mutation = null;
          render();
        }
      }
    })();
  }
  function renderActions() {
    const actions = element('div', 'modn-theme-actions');
    const use = element('button', 'modn-button modn-theme-action', 'Use theme');
    use.type = 'button';
    use.dataset.testid = 'theme-use';
    use.disabled = !state.chosen || Boolean(state.disabled) || locked();
    use.setAttribute('aria-disabled', String(use.disabled));
    use.addEventListener('click', () => {
      if (!state.game || !state.chosen) {
        return;
      }
      const target = state.game;
      const theme = state.chosen;
      const selected = state.variant || null;
      startMutation(async (expected) => {
        const result = await select(target, theme, selected);
        if (expected !== state.generation) {
          return;
        }
        setTheme(result);
        await refresh();
      });
    });
    const defaultButton = element('button', 'modn-button modn-button--quiet modn-theme-action', 'Use default theme');
    defaultButton.type = 'button';
    defaultButton.dataset.testid = 'theme-reset';
    defaultButton.disabled = Boolean(state.disabled) || locked();
    defaultButton.setAttribute('aria-disabled', String(defaultButton.disabled));
    defaultButton.addEventListener('click', () => {
      if (!state.game) {
        return;
      }
      const target = state.game;
      startMutation(async (expected) => {
        const result = await selectNone(target);
        if (expected !== state.generation) {
          return;
        }
        state.chosen = null;
        state.variant = '';
        setTheme(result);
        await refresh();
      });
    });
    const importButton = element('button', 'modn-button modn-button--quiet modn-theme-action', 'Import theme');
    importButton.type = 'button';
    importButton.dataset.testid = 'theme-import';
    importButton.disabled = Boolean(state.disabled) || locked();
    importButton.setAttribute('aria-disabled', String(importButton.disabled));
    importButton.addEventListener('click', () => {
      if (!state.game) {
        return;
      }
      const target = state.game;
      startMutation(async (expected) => {
        try {
          const answer = await importTheme(target);
          if (expected !== state.generation) {
            return;
          }
          if (!answer || answer.cancelled) {
            return;
          }
          state.importDiagnostics = Array.isArray(answer.diagnostics) ? answer.diagnostics : [];
          if (state.importDiagnostics.length === 0) {
            await refresh();
          } else {
            render();
          }
        } catch (error) {
          if (expected !== state.generation) {
            return;
          }
          state.message = error && Array.isArray(error.diagnostics) ? null : messageFor(error);
          state.importDiagnostics =
            error && Array.isArray(error.diagnostics) ? error.diagnostics : [];
          render();
        }
      });
    });
    actions.append(use, defaultButton, importButton);
    panel.append(actions);
  }
  async function chooseAppearance(next) {
    if (state.appearancePending || next === state.appearance) {
      return;
    }
    state.appearancePending = true;
    state.appearanceMessage = null;
    render();
    try {
      await client.setAppearance(next);
      state.appearance = next;
      applyAppearance(next);
    } catch (error) {
      state.appearanceMessage = messageFor(error);
    } finally {
      state.appearancePending = false;
      render();
    }
  }
  function renderAppearance() {
    const block = element('div', 'modn-theme-appearance');
    block.append(element('span', 'modn-theme-source', 'Appearance'));
    const row = element('div', 'modn-theme-actions');
    row.setAttribute('role', 'group');
    row.setAttribute('aria-label', 'Appearance');
    for (const [value, label] of [['system', 'System'], ['light', 'Light'], ['dark', 'Dark']]) {
      const picked = state.appearance === value;
      const button = element(
        'button',
        `modn-button modn-theme-action${picked ? '' : ' modn-button--quiet'}`,
        label,
      );
      button.type = 'button';
      button.dataset.testid = `appearance-${value}`;
      button.setAttribute('aria-pressed', String(picked));
      button.disabled = state.appearancePending;
      button.setAttribute('aria-disabled', String(state.appearancePending));
      button.addEventListener('click', () => {
        void chooseAppearance(value);
      });
      row.append(button);
    }
    block.append(row);
    if (state.appearanceMessage) {
      block.append(element('p', 'modn-theme-status', state.appearanceMessage));
    }
    panel.append(block);
  }
  function render() {
    trigger.setAttribute('aria-expanded', String(state.open));
    panel.replaceChildren();
    renderAppearance();
    if (state.unavailable) {
      line(panel, 'modn-theme-status', `Themes are unavailable: ${state.unavailable}`);
      return;
    }
    if (!state.game) {
      line(panel, 'modn-theme-status', 'Open a game to choose its theme.');
      return;
    }
    const currentBlock = element('div', 'modn-theme-current');
    currentBlock.append(element('p', 'modn-theme-name', state.current.name || 'Default theme'));
    if (state.current.name && state.current.sourceLabel) {
      currentBlock.append(element('p', 'modn-theme-source', state.current.sourceLabel));
    }
    panel.append(currentBlock);
    if (state.disabled) {
      line(panel, 'modn-theme-status', 'Themes are off for this session');
      renderActions();
      return;
    }
    if (state.message) {
      line(panel, 'modn-theme-status', state.message);
    }
    if (state.themes.length > 0) {
      renderList();
    } else {
      line(panel, 'modn-theme-status', 'No themes for this game.');
    }
    renderVariants();
    renderActions();
    const diagnostics = [...state.listDiagnostics, ...state.importDiagnostics];
    if (diagnostics.length > 0) {
      const list = element('ul', 'modn-theme-diagnostics');
      for (const diagnostic of diagnostics) {
        list.append(diagnosticItem(diagnostic));
      }
      panel.append(list);
    }
  }
  function setOpen(next) {
    focusVariant = null;
    state.open = next;
    panel.hidden = !state.open;
    state.message = null;
    state.appearanceMessage = null;
    render();
    if (state.open) {
      void refresh();
    }
  }
  trigger.addEventListener('click', () => {
    setOpen(!state.open);
  });
  root.addEventListener('keydown', (event) => {
    if (event.key !== 'Escape' || !state.open) {
      return;
    }
    event.preventDefault();
    setOpen(false);
    trigger.focus();
  });
  watchSystemTheme(() => {
    state.appearance = appearanceMode();
    render();
  });
  onAppearanceChange((mode) => {
    if (state.appearance !== mode) {
      state.appearance = mode;
      render();
    }
  });
  render();
  return {
    element: root,
    setGame(next) {
      if (next === state.game) {
        return;
      }
      state.game = next || null;
      focusVariant = null;
      state.generation += 1;
      state.themes = [];
      state.listDiagnostics = [];
      state.importDiagnostics = [];
      state.chosen = null;
      state.variant = '';
      state.current = { name: null, sourceLabel: null };
      state.unavailable = null;
      state.disabled = null;
      state.message = null;
      state.mutation = null;
      render();
      if (state.open) {
        void refresh();
      }
    },
    setTheme,
    isOpen() {
      return state.open;
    },
  };
}
