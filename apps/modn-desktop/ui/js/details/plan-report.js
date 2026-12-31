const CONFLICT = /^(\S+) conflicts with installed \S+ \((archive )?(\S+)\)$/;

const BLOCKERS = {
  EXISTING_FILE: 'The game already has files where this mod puts its own. Move them away first.',
  REDMOD_DESTINATION_OCCUPIED:
    'The game already has files where this mod puts its own. Move them away first.',
  NON_DIRECTORY_ANCESTOR: 'The game has a file where this mod needs a folder. Move it away first.',
  LINKED_DESTINATION: 'A folder for this mod is a link. Modn does not install through links.',
  ALIASED_DESTINATION: 'A folder for this mod has another name on this disk. Modn does not write to it.',
  DESTINATION_UNREADABLE: 'Modn cannot read a folder that this mod needs.',
  DUPLICATE_DESTINATION: 'Two files of this mod go to the same place.',
  FILE_DIRECTORY_COLLISION: 'A file and a folder of this mod go to the same place.',
  CASE_COLLISION:
    'A file of this mod has the name of another file, in other upper and lower case. The game reads both as one name.',
  NO_INSTALLABLE_FILES: 'The archive has no files for this game.',
  TOO_MANY_FILES: 'The archive has more files than Modn can install.',
  FILE_TOO_LARGE: 'The archive has a file that is too large for Modn.',
  TOTAL_TOO_LARGE: 'The archive is too large for Modn.',
  EXECUTABLE_PAYLOAD: 'The archive has a program that Modn does not install.',
  SOURCE_CHANGED: 'The archive changed while Modn read it. Try again.',
  NEEDED_MOD_CONFLICT:
    'This mod does not fit with another mod of this change. Both use the same place in the game folder.',
  ALREADY_INSTALLED: 'The same archive is installed already, or another mod of this change has it.',
};
const NO_FILES = 'NO_INSTALLABLE_FILES';
const FRAMEWORK = /_NOT_INSTALLED$/;
const MISSING_FRAMEWORK = 'This mod needs a framework that the game does not have. Install the framework first.';
const REFUSED_ARCHIVE = 'Modn does not accept the files of this archive for this game.';

function objects(value) {
  return Array.isArray(value) ? value.filter((item) => item && typeof item === 'object') : [];
}

function nameOf(reference) {
  return reference.split('/').at(-1);
}

function conflictText(line) {
  const [, blocked, own, installed] = CONFLICT.exec(line) || [];
  if (!blocked) {
    return line;
  }
  const other = own ? 'a mod that you installed from an archive' : `the installed mod ${nameOf(installed)}`;
  return `${nameOf(blocked)} does not work with ${other}.`;
}

function blockersOf(report) {
  return [...objects(report?.plan?.blockers), ...objects(report?.blockers)];
}

function blockerText(code) {
  if (FRAMEWORK.test(code)) {
    return MISSING_FRAMEWORK;
  }
  return Object.hasOwn(BLOCKERS, code) ? BLOCKERS[code] : REFUSED_ARCHIVE;
}

function blockerReasons(report) {
  const blockers = blockersOf(report);
  const uncovered = report?.approval?.uncovered?.executables;
  const asked = Array.isArray(uncovered) ? uncovered : [];
  const reasons = new Map();
  for (const { code, executable } of blockers) {
    const isQuestion = Boolean(executable) && asked.includes(executable);
    const isEcho = code === NO_FILES && blockers.some((other) => other.code !== NO_FILES);
    const isOpen = FRAMEWORK.test(code) && addedMods(report) > 0;
    if (!isQuestion && !isEcho && !isOpen) {
      const text = blockerText(code);
      reasons.set(text, { code: String(code ?? ''), text });
    }
  }
  return [...reasons.values()];
}

function dependencyReason({ reference = '', version, state, archive, source }) {
  const name = nameOf(reference);
  if (state === 'damaged') {
    return `Files of the required mod ${name} changed or are missing. Install ${name} again first.`;
  }
  if (state === 'other_release') {
    return `This mod needs ${name} ${version}, and another version is installed. Update ${name} first.`;
  }
  if (state === 'missing' && !archive && source?.kind === 'manual') {
    return `Modn cannot download the required mod ${name}. Install it from its archive first.`;
  }
  return null;
}

/**
 * Why Modn refuses to install, from the report of `modn install --dry-run`:
 * the blockers of the plan, the mods that do not work together, and the
 * required mods that Modn cannot use as they are. An executable that Modn asks
 * about is no refusal, and a missing framework is none while the install still
 * adds required mods, see `checksAgain`.
 * @param {Object} report
 * @returns {{code: string, text: string}[]}
 */
export function reasonsOf(report) {
  const conflicts = Array.isArray(report?.conflicts) ? report.conflicts : [];
  return [
    ...blockerReasons(report),
    ...conflicts.map((line) => ({ code: 'CONFLICT', text: conflictText(String(line)) })),
    ...objects(report?.dependencies)
      .map(dependencyReason)
      .filter(Boolean)
      .map((text) => ({ code: 'DEPENDENCY_MISSING', text })),
  ];
}

/**
 * What to say when the report has no plan, because Modn does not have the
 * archive yet.
 * @param {Object} report
 * @returns {string} empty when the plan is known
 */
export function archiveText(report) {
  if (!report?.archive_needed || report.plan) {
    return '';
  }
  return report.source?.kind === 'manual'
    ? 'Modn cannot download this archive, so it does not know the files yet.'
    : 'Modn has not downloaded this archive yet, so it does not know the files. Install downloads it.';
}

/**
 * @param {Object} report
 * @returns {number} the required mods that the install also installs
 */
export function addedMods(report) {
  return objects(report?.dependencies).filter(({ state }) => state === 'missing').length;
}

/**
 * Whether the plan misses a framework that a required mod can still bring. The
 * install plans this mod again after it placed the required mods.
 * @param {Object} report
 * @returns {boolean}
 */
export function checksAgain(report) {
  return addedMods(report) > 0 && blockersOf(report).some(({ code }) => FRAMEWORK.test(code));
}
