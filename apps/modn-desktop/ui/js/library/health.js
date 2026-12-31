import { checkHealth, copyDiagnostics } from '../api.js';
import { messageFor } from '../messages.js';
import { showToast } from '../toast.js';
import { element } from './dom.js';
import { createFix, needsMods } from './health-fix.js';
import { findingText, nextStepOf, UNREAD_MODS } from './health-text.js';
import { installedMods } from './package-names.js';

const PANEL_ID = 'modn-health-panel';
const GROUPS = [
  ['problem', 'Problems'],
  ['warning', 'Warnings'],
  ['info', 'Information'],
];

const counted = (count, noun) => `${count} ${noun}${count === 1 ? '' : 's'}`;

/**
 * The short result beside Play. Information alone is no reason to act.
 * @param {import('../api/health.js').Finding[]} findings
 * @returns {{text: string, level: 'ok'|'warning'|'problem'}}
 */
export function resultOf(findings) {
  const count = (severity) => findings.filter((finding) => finding.severity === severity).length;
  const problems = count('problem');
  const warnings = count('warning');
  const text = [
    problems > 0 && counted(problems, 'problem'),
    warnings > 0 && counted(warnings, 'warning'),
  ]
    .filter(Boolean)
    .join(', ');
  if (text === '') {
    return { text: 'No problems found', level: 'ok' };
  }
  return { text, level: problems > 0 ? 'problem' : 'warning' };
}

function groupOf(severity, title, findings, itemOf) {
  const listed = findings.filter((finding) => finding.severity === severity);
  if (listed.length === 0) {
    return [];
  }
  const list = element('ul', 'modn-health__list');
  list.dataset.testid = `health-${severity}`;
  list.append(...listed.map(itemOf));
  return [element('h3', 'modn-health__heading', title), list];
}

/**
 * The health of one installation: a button with the result, and a panel with
 * each finding and its fix. The check never blocks another control.
 * @param {{gameId: string, path: string}} ctx
 * @param {{hooks: Object, launchUndo: Function, hold: () => () => void,
 *   onChanged: () => Promise<void>, onPending: () => void}} options `hold` runs
 *   before a fix, and the function that it returns runs after it. `onChanged`
 *   runs after a fix and starts a new check
 * @returns {{button: HTMLButtonElement, panel: HTMLElement, check: () => Promise<void>,
 *   destroy: () => void}}
 */
export function createHealth(ctx, { hooks, launchUndo, hold, onChanged, onPending }) {
  const button = element('button', 'modn-button modn-button--quiet modn-health__button');
  button.type = 'button';
  button.dataset.testid = 'library-health';
  button.setAttribute('aria-expanded', 'false');
  button.setAttribute('aria-controls', PANEL_ID);

  const panel = element('section', 'modn-card modn-health');
  panel.id = PANEL_ID;
  panel.dataset.testid = 'health-panel';
  panel.hidden = true;
  const title = element('h2', 'modn-health__title', 'Game check');
  title.id = 'modn-health-title';
  title.tabIndex = -1;
  panel.setAttribute('aria-labelledby', title.id);
  const status = element('p', 'modn-status');
  status.setAttribute('role', 'status');
  const results = element('div', 'modn-health__results');
  const again = element('button', 'modn-button modn-button--quiet', 'Check again');
  again.type = 'button';
  again.dataset.testid = 'health-again';
  const copy = element('button', 'modn-button modn-button--quiet', 'Copy diagnostics');
  copy.type = 'button';
  copy.dataset.testid = 'health-copy';
  const actions = element('div', 'modn-actions');
  actions.append(again, copy);
  panel.append(title, status, results, actions);

  let running = null;
  let stale = false;
  let destroyed = false;
  let fixes = new Map();

  function show(text, level) {
    button.textContent = text;
    button.dataset.state = level;
    button.setAttribute('aria-label', `Game check: ${text}`);
  }

  function say(text, isError = false) {
    status.textContent = text;
    status.classList.toggle('modn-status--error', isError);
  }

  async function read() {
    try {
      const { findings, profile } = await checkHealth(ctx);
      const mods = findings.some(needsMods) ? await installedMods(ctx).catch(() => null) : [];
      return { findings, profile, mods };
    } catch (error) {
      return { error };
    }
  }

  function fixOf(finding, found) {
    const key = `${finding.code} ${finding.package}`;
    const running = fixes.get(key);
    if (running?.isBusy()) {
      return [key, running];
    }
    const options = { hooks, launchUndo, hold, onFixed: onChanged, onPending };
    return [key, found.mods && createFix(finding, ctx, found, options)];
  }

  function itemOf(finding, found, next) {
    const item = element('li', 'modn-health__item');
    if (finding.package) {
      const mod = found.mods?.find(({ installedPackage }) => installedPackage.id === finding.package);
      item.append(element('strong', 'modn-health__mod', mod?.name || finding.package));
    }
    item.append(element('span', undefined, findingText(finding)));
    const [key, fix] = fixOf(finding, found);
    const step = nextStepOf(finding) || (!found.mods && needsMods(finding) ? UNREAD_MODS : '');
    if (fix) {
      next.set(key, fix);
      const place = element('div', 'modn-actions');
      place.append(fix.element);
      item.append(place);
    } else if (step) {
      item.append(element('span', 'modn-muted', step));
    }
    return item;
  }

  function draw({ findings, profile, mods, error }) {
    if (error) {
      show('Check failed', 'failed');
      say(`The check did not finish. ${messageFor(error)}`, true);
      results.replaceChildren();
      if (error.code === 'PENDING_TRANSACTION') {
        onPending();
      }
      return;
    }
    const { text, level } = resultOf(findings);
    show(text, level);
    say(`${text}.`);
    const { activeElement } = document;
    const hadFocus = results.contains(activeElement);
    const next = new Map();
    const draft = GROUPS.flatMap(([severity, heading]) =>
      groupOf(severity, heading, findings, (finding) => itemOf(finding, { mods, profile }, next)),
    );
    results.replaceChildren(...draft);
    for (const [key, fix] of fixes) {
      if (!next.has(key) && fix.isBusy()) {
        next.set(key, fix);
      } else if (next.get(key) !== fix) {
        fix.destroy();
      }
    }
    fixes = next;
    if (hadFocus) {
      (results.contains(activeElement) ? activeElement : title).focus();
    }
  }

  async function run() {
    show('Checking…', 'checking');
    say('Checking the game…');
    let answer;
    do {
      stale = false;
      answer = await read();
    } while (stale && !destroyed);
    running = null;
    if (!destroyed) {
      draw(answer);
    }
  }

  function check() {
    stale = true;
    running ??= run();
    return running;
  }

  button.addEventListener('click', () => {
    panel.hidden = !panel.hidden;
    button.setAttribute('aria-expanded', String(!panel.hidden));
  });
  again.addEventListener('click', () => void check());
  copy.addEventListener('click', async () => {
    const hadFocus = document.activeElement === copy;
    copy.disabled = true;
    try {
      await copyDiagnostics(ctx);
      showToast('Diagnostics copied.');
    } catch (error) {
      showToast(messageFor(error));
    } finally {
      copy.disabled = false;
      if (hadFocus && document.activeElement === document.body) {
        copy.focus();
      }
    }
  });

  show('Not checked', 'unknown');
  return {
    button,
    panel,
    check,
    destroy() {
      destroyed = true;
      for (const fix of fixes.values()) {
        fix.destroy();
      }
    },
  };
}
