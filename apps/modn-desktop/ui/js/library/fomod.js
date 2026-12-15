import { installFomod } from '../api.js';
import { createOperationButton, isOperationActive } from '../op-button.js';
import { element } from './dom.js';
import { defaultChoices, problems, selectionsDocument, walk } from './fomod-rules.js';

const RULE_TEXT = {
  exactly_one: 'Choose one',
  at_most_one: 'Choose one or none',
  at_least_one: 'Choose one or more',
  all: 'All options install',
  any: 'Choose any',
};

const TYPE_TEXT = {
  required: 'Required',
  recommended: 'Recommended',
  could_be_usable: 'May not work',
  not_usable: 'Not usable',
};

function fileName(archive) {
  return archive.split(/[\\/]/).pop() || archive;
}

function optionControl(step, group, option, render, locked) {
  const label = element('label', 'modn-fomod__option');
  const input = document.createElement('input');
  input.type = group.rule === 'exactly_one' ? 'radio' : 'checkbox';
  input.name = `fomod-${step.name}-${group.name}`;
  input.dataset.testid = `fomod-option-${step.name}-${group.name}-${option.name}`;
  if (option.type === 'required' || group.rule === 'all') {
    group.chosen.add(option.name);
  }
  input.checked = group.chosen.has(option.name);
  input.disabled =
    locked
    || option.type === 'not_usable'
    || option.type === 'required'
    || group.rule === 'all';
  input.addEventListener('change', () => {
    if (input.type === 'radio') {
      group.chosen.clear();
    }
    if (input.checked) {
      group.chosen.add(option.name);
    } else {
      group.chosen.delete(option.name);
    }
    render();
  });
  label.append(input, element('span', undefined, ` ${option.name}`));
  const type = TYPE_TEXT[option.type];
  if (type) {
    label.append(element('span', 'modn-tag', type));
  }
  return label;
}

/**
 * The FOMOD option wizard for one local archive: every visible step with its
 * groups and options. Install runs a dry run of the choices, then the
 * reviewed install; Cancel closes the sheet without a change.
 * @param {Object} schema `modn fomod show` JSON
 * @param {string} archive
 * @param {{gameId: string, path: string}} ctx
 * @param {{hooks: Object, launchUndo: Function|null,
 *   onDone: () => void|Promise<void>, onError?: (message: string) => void,
 *   install?: ({runId: string, selections: Object}) => Promise<*>>} options
 *   `install` replaces the local-archive install; a direct Nexus install
 *   supplies its own and takes the handle instead of an archive path.
 * @returns {HTMLElement}
 */
export function createFomodSheet(schema, archive, ctx, options) {
  const choices = defaultChoices(schema);
  const sheet = element('section', 'modn-card modn-fomod');
  sheet.dataset.testid = 'fomod-wizard';
  sheet.setAttribute('aria-label', `Installer options for ${fileName(archive)}`);
  sheet.append(element('h2', undefined, `Choose options for ${fileName(archive)}`));
  if (schema.defaults_error) {
    sheet.append(element('p', 'modn-status modn-status--error', schema.defaults_error));
  }
  const stepsHost = element('div', 'modn-fomod__steps');
  const issues = element('ul', 'modn-fomod__problems');
  issues.dataset.testid = 'fomod-problems';
  issues.setAttribute('role', 'alert');
  let current = [];
  let operationActive = false;

  const install = createOperationButton({
    ...options.hooks,
    launchUndo: options.launchUndo,
    label: 'Install with these options',
    action: 'Install',
    testId: 'fomod-install',
    ariaLabel: `Install ${fileName(archive)} with the chosen options`,
    prepare: async () =>
      problems(current).length === 0 ? { selections: selectionsDocument(current) } : null,
    run: ({ runId, params }) =>
      options.install
        ? options.install({ runId, selections: params.selections })
        : installFomod({
            gameId: ctx.gameId,
            path: ctx.path,
            archive,
            selections: params.selections,
            runId,
          }),
    onSettled: options.onDone,
    onError: options.onError,
    onStateChange: (name) => {
      operationActive = isOperationActive(name);
      render();
    },
  });

  const cancel = element('button', 'modn-button modn-button--quiet', 'Cancel');
  cancel.type = 'button';
  cancel.dataset.testid = 'fomod-cancel';
  cancel.addEventListener('click', () => {
    install.destroy();
    void options.onDone();
  });

  function render() {
    current = walk(schema, choices);
    stepsHost.replaceChildren();
    for (const step of current.filter((item) => item.visible)) {
      const block = element('div', 'modn-fomod__step');
      block.append(element('h3', undefined, step.name));
      for (const group of step.groups) {
        const set = element('fieldset', 'modn-fomod__group');
        set.append(
          element('legend', undefined, `${group.name}: ${RULE_TEXT[group.rule] ?? group.rule}`),
        );
        for (const option of group.options) {
          set.append(optionControl(step, group, option, render, operationActive));
        }
        block.append(set);
      }
      stepsHost.append(block);
    }
    current = walk(schema, choices);
    const found = problems(current);
    issues.replaceChildren(...found.map((text) => element('li', undefined, text)));
    install.setExternalDisabled(found.length > 0);
    cancel.disabled = operationActive;
  }

  const actions = element('div', 'modn-actions');
  actions.append(install.element, cancel);
  sheet.append(stepsHost, issues, actions);
  render();
  return sheet;
}
