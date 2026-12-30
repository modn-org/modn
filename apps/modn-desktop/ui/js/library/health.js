import { checkHealth, copyDiagnostics } from '../api.js';
import { messageFor } from '../messages.js';
import { showToast } from '../toast.js';
import { element } from './dom.js';
import { findingText } from './health-text.js';
import { packageNames } from './package-names.js';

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

function groupOf(severity, title, findings, names) {
  const listed = findings.filter((finding) => finding.severity === severity);
  if (listed.length === 0) {
    return [];
  }
  const list = element('ul', 'modn-health__list');
  list.dataset.testid = `health-${severity}`;
  list.append(
    ...listed.map((finding) => {
      const item = element('li', 'modn-health__item');
      if (finding.package) {
        item.append(
          element('strong', 'modn-health__mod', names.get(finding.package) || finding.package),
        );
      }
      item.append(element('span', undefined, findingText(finding)));
      return item;
    }),
  );
  return [element('h3', 'modn-health__heading', title), list];
}

/**
 * The health of one installation: a button with the result, and a panel with
 * each finding. The check never blocks another control.
 * @param {{gameId: string, path: string}} ctx
 * @returns {{button: HTMLButtonElement, panel: HTMLElement, check: () => Promise<void>,
 *   destroy: () => void}}
 */
export function createHealth(ctx) {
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
      const { findings } = await checkHealth(ctx);
      const names = findings.some((finding) => finding.package)
        ? await packageNames(ctx).catch(() => new Map())
        : new Map();
      return { findings, names };
    } catch (error) {
      return { error };
    }
  }

  function draw({ findings, names, error }) {
    if (error) {
      show('Check failed', 'failed');
      say(`The check did not finish. ${messageFor(error)}`, true);
      results.replaceChildren();
      return;
    }
    const { text, level } = resultOf(findings);
    show(text, level);
    say(`${text}.`);
    results.replaceChildren(
      ...GROUPS.flatMap(([severity, heading]) => groupOf(severity, heading, findings, names)),
    );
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
    },
  };
}
