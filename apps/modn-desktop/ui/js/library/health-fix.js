import { applyProfile, enableMod, installMod, planInstall, repairMod } from '../api.js';
import { messageFor } from '../messages.js';
import { createOperationButton, isOperationActive } from '../op-button.js';
import { showToast } from '../toast.js';
import { element } from './dom.js';
import { isDisabled } from './enable.js';

const LOADERS = {
  ARCHIVEXL_NOT_INSTALLED: ['archivexl', 'ArchiveXL'],
  CET_NOT_INSTALLED: ['cet', 'Cyber Engine Tweaks'],
  CODEWARE_NOT_INSTALLED: ['codeware', 'Codeware'],
  INPUT_LOADER_NOT_INSTALLED: ['input-loader', 'Input Loader'],
  LOVELY_MISSING: ['lovely', 'Lovely'],
  RED4EXT_NOT_INSTALLED: ['red4ext', 'RED4ext'],
  REDSCRIPT_NOT_INSTALLED: ['redscript', 'redscript'],
  TWEAKXL_NOT_INSTALLED: ['tweakxl', 'TweakXL'],
};

/**
 * Whether the fix of a finding depends on the mods that Modn manages.
 * @param {import('../api/health.js').Finding} finding
 * @returns {boolean}
 */
export function needsMods({ code, package: packageId }) {
  return packageId !== null || Object.hasOwn(LOADERS, code);
}

/**
 * @typedef {{element: HTMLElement, isBusy: () => boolean, destroy: () => void}} Fix
 */

const REPAIR_DRIFT =
  'Modn did not repair the mod, because a file or a folder is not in the state that Modn expects. Read the results of the new check.';

/** @returns {Fix} */
function writeButton({ label, name, run, done, drift }, { hold, onFixed, onPending }) {
  const button = element('button', 'modn-button', label);
  button.type = 'button';
  button.dataset.testid = 'health-fix';
  button.setAttribute('aria-label', `${label} ${name}`);
  let busy = false;
  button.addEventListener('click', async () => {
    const hadFocus = document.activeElement === button;
    const release = hold();
    busy = true;
    button.disabled = true;
    try {
      if ((await run()) !== null) {
        showToast(done);
        await onFixed();
      }
    } catch (error) {
      if (error?.code === 'PENDING_TRANSACTION') {
        onPending();
      } else if (drift && error?.code === 'PROFILE_DRIFT') {
        showToast(`${name}: ${drift}`);
        await onFixed();
      } else {
        showToast(`${name}: ${messageFor(error)}`);
      }
    } finally {
      release();
      busy = false;
      button.disabled = false;
      if (hadFocus && document.activeElement === document.body) {
        button.focus();
      }
    }
  });
  return { element: button, isBusy: () => busy, destroy: () => {} };
}

/** @returns {Fix} */
function installButton(modId, name, ctx, { hooks, launchUndo, hold, onFixed, onPending }) {
  const target = { ...ctx, modId };
  let release = null;
  const operation = createOperationButton({
    ...hooks,
    launchUndo,
    label: `Install ${name}`,
    action: 'Install',
    testId: 'health-fix',
    ask: true,
    plan: () => planInstall(target),
    run: ({ runId, approvals }) =>
      installMod({
        ...target,
        allowNativeInjector: approvals.native,
        allowExecutables: approvals.executables,
        runId,
      }),
    onSettled: onFixed,
    onStateChange: (state) => {
      if (isOperationActive(state)) {
        release ??= hold();
      } else {
        release?.();
        release = null;
      }
    },
    onBlocked: (reason, code) => {
      if (code === 'PENDING_TRANSACTION') {
        onPending();
      } else {
        showToast(`${name}: ${reason}`);
      }
    },
  });
  return {
    element: operation.element,
    isBusy: () => isOperationActive(operation.button.dataset.state),
    destroy: operation.destroy,
  };
}

/**
 * The button that fixes one finding, or null when Modn has no fix for it.
 * @param {import('../api/health.js').Finding} finding
 * @param {{gameId: string, path: string}} ctx
 * @param {{mods: import('./data.js').LibraryModel[], profile: string|null}} found
 * @param {{hooks: Object, launchUndo: Function, hold: () => () => void,
 *   onFixed: () => Promise<void>,
 *   onPending: () => void}} options
 * @returns {Fix|null}
 */
export function createFix({ code, package: packageId }, ctx, { mods, profile }, options) {
  const enable = (id, name) =>
    writeButton(
      {
        label: 'Enable',
        name,
        run: () => enableMod({ ...ctx, packageId: id }),
        done: `${name} enabled`,
      },
      options,
    );
  if (Object.hasOwn(LOADERS, code)) {
    const [modId, name] = LOADERS[code];
    const installed = mods.find((mod) => mod.modId === modId)?.installedPackage;
    if (!installed) {
      return installButton(modId, name, ctx, options);
    }
    return isDisabled(installed) ? enable(installed.id, name) : null;
  }
  const name =
    mods.find(({ installedPackage }) => installedPackage.id === packageId)?.name ?? packageId;
  switch (code) {
    case 'REQUIRED_PACKAGE_OFF':
      return enable(packageId, name);
    case 'OWNED_FILE_MISSING':
    case 'OWNED_FILE_MODIFIED':
      return writeButton(
        {
          label: 'Repair',
          name,
          run: () => repairMod({ ...ctx, packageId, name }),
          done: `${name} repaired`,
          drift: REPAIR_DRIFT,
        },
        options,
      );
    case 'WINNER_MISMATCH':
      return writeButton(
        {
          label: 'Repair',
          name,
          run: () => applyProfile({ ...ctx, name: profile }),
          done: `${name} repaired`,
        },
        options,
      );
    default:
      return null;
  }
}
