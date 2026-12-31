import { createProfile } from '../api.js';
import { messageFor } from '../messages.js';
import { element } from './dom.js';

const EMPTY = 'empty';
const COPY = 'copy';

function startChoice(id, value, label, checked) {
  const row = element('div', 'modn-profiles__choice');
  const input = document.createElement('input');
  input.type = 'radio';
  input.name = 'modn-profile-start';
  input.id = id;
  input.value = value;
  input.checked = checked;
  input.dataset.testid = `profile-start-${value}`;
  const text = element('label', undefined, label);
  text.setAttribute('for', id);
  row.append(input, text);
  return { row, input };
}

/**
 * The form that creates a profile, with the mods of the active profile or
 * without mods. A new profile is not active, so no game file changes.
 * @param {{gameId: string, path: string}} ctx
 * @param {{active: () => string, onCreated: (name: string) => void|Promise<void>,
 *   onPending: () => void}} options
 * @returns {{element: HTMLFormElement}}
 */
export function createProfileForm(ctx, { active, onCreated, onPending }) {
  const form = element('form', 'modn-profiles__form');
  const title = element('h3', '', 'New profile');
  title.id = 'modn-profile-form-title';
  form.setAttribute('aria-labelledby', title.id);
  form.setAttribute('novalidate', '');

  const field = element('div', 'modn-profiles__field');
  const label = element('label', 'modn-library__label', 'Name');
  label.setAttribute('for', 'modn-profile-name');
  const name = document.createElement('input');
  name.className = 'modn-input';
  name.type = 'text';
  name.id = 'modn-profile-name';
  name.required = true;
  name.autocomplete = 'off';
  name.spellcheck = false;
  name.dataset.testid = 'profile-name';
  name.setAttribute('aria-describedby', 'modn-profile-name-error');
  const problem = element('p', 'modn-status modn-status--error');
  problem.id = 'modn-profile-name-error';
  problem.setAttribute('role', 'alert');
  problem.dataset.testid = 'profile-name-error';
  field.append(label, name, problem);

  const start = element('fieldset', 'modn-profiles__start');
  const copy = startChoice('modn-profile-start-copy', COPY, 'The mods of the active profile', true);
  const empty = startChoice('modn-profile-start-empty', EMPTY, 'No mods', false);
  start.append(element('legend', 'modn-library__label', 'Start with'), copy.row, empty.row);

  const submit = element('button', 'modn-button', 'Create profile');
  submit.type = 'submit';
  submit.dataset.testid = 'profile-create';
  form.append(title, field, start, submit);

  function showProblem(message) {
    problem.textContent = message;
    if (message) {
      name.setAttribute('aria-invalid', 'true');
    } else {
      name.removeAttribute('aria-invalid');
    }
  }

  function problemOf(value) {
    if (!value) {
      return 'Enter a name.';
    }
    return value.startsWith('-') ? 'Start the name with another character than a hyphen.' : '';
  }

  name.addEventListener('input', () => {
    if (problem.textContent) {
      showProblem('');
    }
  });

  form.addEventListener('submit', async (event) => {
    event.preventDefault();
    const wanted = name.value.trim();
    const found = problemOf(wanted);
    showProblem(found);
    if (found) {
      name.focus();
      return;
    }
    const hadFocus = document.activeElement === submit;
    submit.disabled = true;
    try {
      await createProfile({ ...ctx, name: wanted, copyOf: copy.input.checked ? active() : null });
      name.value = '';
      await onCreated(wanted);
    } catch (error) {
      if (error?.code === 'PENDING_TRANSACTION') {
        onPending();
      } else {
        showProblem(messageFor(error));
        name.focus();
      }
    } finally {
      submit.disabled = false;
      if (hadFocus && document.activeElement === document.body) {
        submit.focus();
      }
    }
  });

  return { element: form };
}
