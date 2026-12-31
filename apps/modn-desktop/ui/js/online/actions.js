import { cancelRun, changeOnline, listPackages, reviewOnline, uninstall } from '../api.js';
import { createActivity } from '../details/activity.js';
import { detailsHref, element, onViewAbort } from '../library/dom.js';
import { isDisabled } from '../library/enable.js';
import { onlineHref, pageHref } from '../library/pages.js';
import { messageFor } from '../messages.js';
import { createOperationButton } from '../op-button.js';
import { displayPath } from '../path.js';
import { showToast } from '../toast.js';
import { openOnlineReview } from './review.js';

function isOlder(version, other) {
  return version.localeCompare(other, 'en', { numeric: true }) < 0;
}

function changeFor(entry, installed) {
  if (!installed) {
    return entry.version && !entry.catalog ? 'install' : null;
  }
  const isOutdated = entry.version && isOlder(installed.provider.version, entry.version);
  return isOutdated && installed.pinned !== true ? 'update' : null;
}

function stateOf(installed) {
  if (!installed) {
    return 'Not installed';
  }
  return [
    `Version ${installed.provider.version} is installed`,
    isDisabled(installed) && 'Disabled',
    installed.pinned === true && 'Pinned',
  ].filter(Boolean).join(' · ');
}

function blockedText(change, name) {
  return `Modn cannot plan this change with the installed mods. Run "modn online ${change} ${name} --dry-run" in a terminal to see the reason.`;
}

function unreadyText({ package: name, version, reason, installed, catalog }, own) {
  switch (name === own ? 'own' : reason) {
    case 'own':
      return 'Files of this mod changed or are missing. Open the health check on Home and repair it first.';
    case 'in_bucket':
      return `This mod needs ${name}. The bucket ${catalog.bucket} has it as ${catalog.mod_id}. Install that one first.`;
    case 'older':
      return `This mod needs ${name} ${version}, and version ${installed} is installed. Update it first.`;
    default:
      return `This mod needs ${name}, and files of it changed or are missing. Open the health check on Home and repair it first.`;
  }
}

/**
 * The state of one online mod in the selected game, with Install, Update and
 * Uninstall. Install and Update first download the mod with the mods it needs,
 * and then open the protected review.
 * @param {{gameId: string, package: string, path: string}} ctx
 * @param {AbortSignal} [signal]
 */
export function createOnlineActions(ctx, signal) {
  const activity = createActivity(ctx);
  const status = element('div');
  const state = element('p', 'modn-details__state');
  state.dataset.testid = 'online-mod-state';
  const row = element('div', 'modn-actions');
  const problem = element('p', 'modn-status');
  problem.dataset.testid = 'online-mod-problem';
  problem.setAttribute('role', 'status');
  const fix = element('a', 'modn-link');
  fix.dataset.testid = 'online-mod-fix';
  fix.hidden = true;
  status.append(problem, fix, activity.element);
  let page = null;
  let buttons = [];
  let drawn = '';
  let review = null;
  let reviewRun = null;
  let turn = 0;

  activity.show({
    reload: refresh,
    onChange(busy) {
      for (const button of buttons) {
        button.setExternalDisabled(busy);
      }
    },
  });

  function canKeep(next) {
    const isBlocked = buttons.some(({ button }) => button.dataset.state === 'blocked');
    return next === drawn && !isBlocked;
  }

  function release() {
    for (const button of buttons) {
      button.destroy();
    }
    buttons = [];
  }

  onViewAbort(signal, () => {
    activity.leave();
    if (reviewRun) {
      cancelRun({ runId: reviewRun }).catch(() => {});
    }
    review?.close();
    release();
  });

  function showProblem(text, link = null) {
    problem.textContent = text;
    problem.classList.toggle('modn-status--error', text !== '');
    fix.hidden = !link;
    if (link) {
      fix.textContent = `Open ${link.name}`;
      fix.href = link.href;
    }
  }

  function showUnready(need) {
    const links = {
      in_bucket: () => ({ name: need.catalog.mod_id, href: detailsHref(ctx, need.catalog.mod_id) }),
      older: () => (need.catalog ? links.in_bucket() : {
        name: need.package, href: onlineHref(ctx, need.package),
      }),
      damaged: () => ({ name: 'Home', href: pageHref(ctx, 'home') }),
    };
    showProblem(unreadyText(need, page.entry.package), links[need.reason]());
  }

  function showReview(report, change, start) {
    if (report.unready) {
      showUnready(report.unready);
      return;
    }
    if (report.packages.length === 0) {
      showToast(`${page.entry.name} is up to date`);
      void refresh();
      return;
    }
    const { launchUndo } = activity.follow();
    review = openOnlineReview({
      report,
      change,
      name: page.entry.name,
      site: page.provider.name,
      target: displayPath(ctx.path),
      launchUndo,
      onInstall: ({ native, executables }, { runId }) =>
        changeOnline({
          ...ctx,
          change,
          review: report.review_identity,
          allowNativeInjector: native,
          allowExecutables: executables,
          runId,
        }),
      onStale: start,
      onDismiss: refresh,
      onDone: refresh,
    });
  }

  function changeButton(change) {
    const label = change === 'update' ? 'Update' : 'Install';
    let report = null;
    const { onStateChange } = activity.follow();
    const button = createOperationButton({
      label,
      action: label,
      ariaLabel: `${label} ${page.entry.name}`,
      testId: 'online-change',
      run: async ({ runId }) => {
        showProblem('');
        reviewRun = runId;
        try {
          report = await reviewOnline({ ...ctx, change, runId });
        } finally {
          reviewRun = null;
        }
      },
      onStateChange,
      onDone: () => showReview(report, change, button.start),
      onError: showProblem,
      onBlocked: (reason, code) => {
        button.reset();
        showProblem(code === 'PLAN_BLOCKED' ? blockedText(change, page.entry.package) : reason);
      },
    });
    return button;
  }

  function uninstallButton(installed) {
    return createOperationButton({
      ...activity.follow(),
      label: 'Uninstall',
      action: 'Uninstall',
      ariaLabel: `Uninstall ${page.entry.name}`,
      testId: 'online-uninstall',
      run: ({ runId }) => {
        showProblem('');
        return uninstall({ gameId: ctx.gameId, path: ctx.path, packageId: installed.id, runId });
      },
      onError: showProblem,
    });
  }

  async function refresh() {
    if (signal?.aborted) {
      return;
    }
    if (!ctx.path) {
      state.textContent = 'Choose an installation first.';
      return;
    }
    const current = ++turn;
    let packages;
    try {
      packages = await listPackages({ gameId: ctx.gameId, path: ctx.path });
    } catch (error) {
      showProblem(messageFor(error));
      return;
    }
    if (signal?.aborted || current !== turn) {
      return;
    }
    const { entry, provider } = page;
    const installed = packages.find(
      ({ provider: origin }) => origin?.provider === provider.id && origin.package === entry.package,
    );
    const change = changeFor(entry, installed);
    showProblem('');
    state.textContent = stateOf(installed);
    const next = JSON.stringify([entry, change, installed?.id]);
    if (canKeep(next)) {
      return;
    }
    const hadFocus = row.contains(document.activeElement);
    release();
    drawn = next;
    if (change) {
      buttons.push(changeButton(change));
    }
    if (installed) {
      buttons.push(uninstallButton(installed));
    }
    row.replaceChildren(...buttons.map(({ element: node }) => node));
    if (hadFocus) {
      buttons[0]?.button.focus();
    }
  }

  return {
    /** Says whether the game has the mod. */
    state,
    /** Holds the last problem with its link, and the Undo of a toast. */
    status,
    /** Holds Install or Update, and Uninstall. */
    buttons: row,
    /** @param {Awaited<ReturnType<typeof import('../api.js').onlineMod>>} answer */
    show(answer) {
      page = answer;
      return refresh();
    },
  };
}
