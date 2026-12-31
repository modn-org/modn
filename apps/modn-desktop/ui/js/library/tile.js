import { installMod, planInstall, undo, uninstall, update } from '../api.js';
import { createOperationButton, isOperationActive } from '../op-button.js';
import { showToast } from '../toast.js';
import { element, detailsHref, initials } from './dom.js';
import { createEnableButton, isDisabled } from './enable.js';
import { onlineHref } from './pages.js';
import { createPinButton } from './pin.js';

/**
 * Shared Undo plumbing: the undo command every operation button uses.
 * @param {string} gameId
 * @returns {{runUndo: Function}}
 */
export function undoHooks(gameId) {
  return {
    runUndo: ({ runId, operationId, approvals }) =>
      undo({
        operationId,
        runId,
        allowNativeInjector: approvals.native,
        allowExecutables: approvals.executables,
      }),
  };
}

function isActiveButtonState(buttonState) {
  return buttonState === 'running'
    || buttonState === 'finishing'
    || isOperationActive(buttonState);
}

function operationEntry(operations, key, build) {
  const current = operations.get(key);
  if (current) {
    const buttonState = current.button.button.dataset.state;
    if (isActiveButtonState(buttonState)) {
      return current;
    }
    current.button.destroy();
    operations.delete(key);
  }
  const entry = { button: build() };
  operations.set(key, entry);
  return entry;
}

function stateOf({ installedPackage, hasUpdate }) {
  if (!installedPackage) {
    return 'Not installed';
  }
  const state = hasUpdate ? 'Update available' : 'Installed';
  return isDisabled(installedPackage) ? `${state} · Disabled` : state;
}

function operationSubject(model) {
  const installed = model.installedPackage;
  return installed ? `package-${installed.id}` : `${model.bucket}:${model.modId}`;
}

function runningEntries(operations, subject, offered) {
  const entries = [];
  for (const [key, entry] of operations) {
    if (!key.endsWith(`:${subject}`) || offered.includes(entry)) {
      continue;
    }
    const state = entry.button.button.dataset.state;
    if (isActiveButtonState(state)) {
      entries.push(entry);
    }
  }
  return entries;
}

/**
 * @param {import('./data.js').LibraryModel} model
 * @param {{gameId: string, path: string}} ctx
 * @param {{
 *   onChanged: () => void|Promise<void>,
 *   operations: Map<string, {button: ReturnType<typeof createOperationButton>}>,
 *   undoHost?: HTMLElement|null,
 *   onPending?: () => void,
 *   hold?: () => () => void,
 *   thumbnails?: {watch: (model: Object, art: HTMLElement) => void}|null,
 * }} options
 * @returns {HTMLLIElement}
 */
export function createTile(
  model,
  ctx,
  { onChanged, operations, undoHost = null, onPending = null, hold, thumbnails = null },
) {
  const hooks = undoHooks(ctx.gameId);
  const installed = model.installedPackage;
  const tile = element('li', 'modn-card modn-tile');
  tile.dataset.testid = `mod-tile-${model.modId}`;
  tile.dataset.modId = model.modId;
  tile.dataset.installed = installed ? 'true' : 'false';

  const art = element('div', 'modn-tile__art');
  art.setAttribute('aria-hidden', 'true');
  art.append(element('span', 'modn-tile__initials', initials(model.name)));
  thumbnails?.watch(model, art);

  const body = element('div', 'modn-tile__body');
  const name = element('a', 'modn-tile__name', model.name);
  const origin = installed?.provider || null;
  name.href = origin ? onlineHref(ctx, origin.package) : detailsHref(ctx, model.modId);
  name.dataset.testid = 'mod-tile-details';
  name.setAttribute('aria-label', `Open details for ${model.name}`);

  const meta = [origin ? 'Online mod' : model.bucket, model.version].filter(Boolean).join(' · ');
  body.append(name);
  body.append(element('p', 'modn-muted', meta || 'Local archive'));
  if (model.authors && model.authors.length > 0) {
    body.append(element('p', 'modn-muted', `By ${model.authors.join(', ')}`));
  }

  const tags = element('div', 'modn-tile__tags');
  if (model.nativeInjector) {
    tags.append(element('span', 'modn-tag modn-tile__warning', 'Native code'));
  }
  for (const tag of (model.tags || []).slice(0, 3)) {
    tags.append(element('span', 'modn-tag', tag));
  }
  if (installed?.pinned === true) {
    tags.append(element('span', 'modn-tag', 'Pinned'));
  }
  if (tags.childElementCount > 0) {
    body.append(tags);
  }

  const state = element('p', 'modn-tile__state', stateOf(model));
  const actions = element('div', 'modn-tile__actions');
  body.append(state, actions);

  const undoToast = undoHost
    ? createUndoLauncher({ host: undoHost, ...hooks, onSettled: onChanged })
    : null;
  const buttons = [];
  const subject = operationSubject(model);
  const settingsFor = (kind) => ({
    onSettled: onChanged,
    runUndo: hooks.runUndo,
    launchUndo: undoToast,
    onBlocked: (reason, code) => {
      if (code === 'PENDING_TRANSACTION' && onPending) {
        onPending();
      } else if (!operations.get(`${kind}:${subject}`)?.button.element.isConnected) {
        showToast(`${model.name}: ${reason}`);
      }
    },
  });

  if (installed) {
    buttons.push(
      operationEntry(operations, `uninstall:${subject}`, () =>
        createOperationButton({
          ...settingsFor('uninstall'),
          ask: true,
          label: 'Uninstall',
          action: 'Uninstall',
          ariaLabel: `Uninstall ${model.name}`,
          run: ({ runId }) =>
            uninstall({
              gameId: ctx.gameId,
              path: ctx.path,
              packageId: installed.id,
              runId,
            }),
        }),
      ),
    );
    if (model.hasUpdate) {
      buttons.push(
        operationEntry(operations, `update:${subject}`, () =>
          createOperationButton({
            ...settingsFor('update'),
            ask: true,
            label: 'Update',
            action: 'Update',
            ariaLabel: `Update ${model.name}`,
            plan: () =>
              planInstall({
                gameId: ctx.gameId,
                path: ctx.path,
                modId: model.modId,
              }),
            run: ({ runId, approvals }) =>
              update({
                gameId: ctx.gameId,
                path: ctx.path,
                packageId: installed.id,
                allowNativeInjector: approvals.native,
                allowExecutables: approvals.executables,
                runId,
              }),
          }),
        ),
      );
    }
  } else {
    buttons.push(
      operationEntry(operations, `install:${subject}`, () =>
        createOperationButton({
          ...settingsFor('install'),
          ask: true,
          label: 'Install',
          action: 'Install',
          ariaLabel: `Install ${model.name}`,
          plan: () =>
            planInstall({
              gameId: ctx.gameId,
              path: ctx.path,
              modId: model.modId,
            }),
          run: ({ runId, approvals }) =>
            installMod({
              gameId: ctx.gameId,
              path: ctx.path,
              modId: model.modId,
              allowNativeInjector: approvals.native,
              allowExecutables: approvals.executables,
              runId,
            }),
        }),
      ),
    );
  }
  buttons.push(...runningEntries(operations, subject, buttons));
  for (const entry of buttons) {
    actions.append(entry.button.element);
  }
  if (isDisabled(installed)) {
    actions.append(createEnableButton(installed, model.name, ctx, { onChanged, onPending, hold }));
  }
  if (installed) {
    actions.append(createPinButton(installed, model.name, ctx, onChanged, onPending));
  }

  tile.append(art, body);
  return tile;
}

/**
 * Returns the Undo action a toast offers. Each action owns a fresh operation
 * button in a stable host, so a grid refresh may replace the button that
 * showed the toast without making its Undo a no-op. The fresh button offers
 * the same launcher again, so every later Undo starts from a live button.
 * The button keeps the operation ID across retries, and the temporary row
 * leaves the host as soon as the attempt settles, except while an approval
 * ask waits for the user.
 * @param {{
 *   host: HTMLElement,
 *   runUndo: (args: Object) => Promise<unknown>,
 *   onSettled?: () => void|Promise<void>,
 *   follow?: (close: () => void) => {onSettled: Function, onStateChange: Function},
 * }} options `follow` gives fresh hooks to each launched Undo; `close` ends
 *   that Undo and its approval ask
 * @returns {(operationId: string) => void}
 */
export function createUndoLauncher({ host, runUndo, onSettled, follow = () => ({ onSettled }) }) {
  const launch = (operationId) => {
    if (!operationId) {
      return;
    }
    const row = element('div');
    const followed = follow(() => runner.destroy());
    const runner = createOperationButton({
      label: 'Undo',
      action: 'Undo',
      run: (args) => runUndo({ ...args, operationId }),
      testId: 'toast-undo-button',
      ariaLabel: 'Undo the last operation',
      ask: true,
      runUndo,
      launchUndo: launch,
      onStateChange: followed.onStateChange,
      onSettled: async () => {
        try {
          await followed.onSettled();
        } finally {
          row.remove();
        }
      },
      onError: () => row.remove(),
      onBlocked: (reason) => {
        showToast(reason);
        row.remove();
      },
      onDeclined: () => row.remove(),
    });
    row.append(runner.element);
    host.append(row);
    void runner.start({
      label: 'Undo',
      action: 'Undo',
      operationId,
      params: {},
      approvals: { native: false, executables: [] },
    });
  };
  return launch;
}
