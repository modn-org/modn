/**
 * FOMOD wizard rules over the `modn fomod show` schema: step visibility,
 * option types, group rules and the `--fomod=FILE` document. The CLI checks
 * the same rules again in its dry run.
 */

/**
 * Whether `condition` holds for `flags`. An unset flag has the value ''.
 * @param {Object|null} condition
 * @param {Map<string, string>} flags
 * @returns {boolean}
 */
export function holds(condition, flags) {
  if (!condition) {
    return true;
  }
  if (condition.flag) {
    return (flags.get(condition.flag.name) ?? '') === condition.flag.value;
  }
  if (Array.isArray(condition.all)) {
    return condition.all.every((part) => holds(part, flags));
  }
  if (Array.isArray(condition.any)) {
    return condition.any.some((part) => holds(part, flags));
  }
  return false;
}

/**
 * The type of `option` for `flags`: the first pattern that holds, else its
 * default type.
 * @returns {string}
 */
export function optionType(option, flags) {
  const pattern = (option.type_patterns ?? []).find((item) => holds(item.condition, flags));
  return pattern ? pattern.type : option.default_type;
}

function key(step, group) {
  return `${step}\u0000${group}`;
}

/**
 * The choices of bare `--fomod`, as a map from step and group to names.
 * @param {Object} schema
 * @returns {Map<string, Set<string>>}
 */
export function defaultChoices(schema) {
  const choices = new Map();
  for (const choice of schema.defaults ?? []) {
    choices.set(key(choice.step, choice.group), new Set(choice.plugins));
  }
  return choices;
}

/**
 * The chosen names of one group.
 * @param {Map<string, Set<string>>} choices
 * @returns {Set<string>}
 */
export function chosenIn(choices, step, group) {
  const k = key(step, group);
  if (!choices.has(k)) {
    choices.set(k, new Set());
  }
  return choices.get(k);
}

/**
 * The steps in order, each with whether it shows, and each option with its
 * type under the flags that the earlier visible steps set.
 * @param {Object} schema
 * @param {Map<string, Set<string>>} choices
 */
export function walk(schema, choices) {
  const flags = new Map();
  return (schema.steps ?? []).map((step) => {
    const visible = holds(step.visible, flags);
    const groups = step.groups.map((group) => {
      const chosen = chosenIn(choices, step.name, group.name);
      const options = group.options.map((option) => ({
        name: option.name,
        type: optionType(option, flags),
        flags: option.flags ?? [],
      }));
      return { name: group.name, rule: group.rule, options, chosen };
    });
    if (visible) {
      for (const group of groups) {
        for (const option of group.options) {
          if (group.chosen.has(option.name)) {
            for (const flag of option.flags) {
              flags.set(flag.name, flag.value);
            }
          }
        }
      }
    }
    return { name: step.name, visible, groups };
  });
}

const RULES = {
  exactly_one: [(count) => count === 1, 'needs exactly one option'],
  at_most_one: [(count) => count <= 1, 'takes at most one option'],
  at_least_one: [(count) => count >= 1, 'needs at least one option'],
  any: [() => true, ''],
};

/**
 * The reasons the CLI would refuse these choices; empty when they are valid.
 * @param {ReturnType<typeof walk>} steps
 * @returns {string[]}
 */
export function problems(steps) {
  const found = [];
  for (const step of steps.filter((item) => item.visible)) {
    for (const group of step.groups) {
      const where = `${step.name} / ${group.name}`;
      const chosen = group.options.filter((option) => group.chosen.has(option.name));
      for (const option of chosen) {
        if (option.type === 'not_usable') {
          found.push(`${where}: ${option.name} cannot be used`);
        }
      }
      for (const option of group.options) {
        if (option.type === 'required' && !group.chosen.has(option.name)) {
          found.push(`${where}: ${option.name} is required`);
        }
      }
      if (group.rule === 'all') {
        if (chosen.length !== group.options.length) {
          found.push(`${where} needs every option`);
        }
      } else {
        const [ok, text] = RULES[group.rule] ?? [() => false, `has the unknown rule ${group.rule}`];
        if (!ok(chosen.length)) {
          found.push(`${where} ${text}`);
        }
      }
    }
  }
  return found;
}

/**
 * The `--fomod=FILE` document: the choices of the visible steps only.
 * @param {ReturnType<typeof walk>} steps
 * @returns {{steps: Object<string, Object<string, string[]>>}}
 */
export function selectionsDocument(steps) {
  const document = { steps: {} };
  for (const step of steps.filter((item) => item.visible)) {
    const groups = {};
    for (const group of step.groups) {
      groups[group.name] = group.options
        .map((option) => option.name)
        .filter((name) => group.chosen.has(name));
    }
    document.steps[step.name] = groups;
  }
  return document;
}
