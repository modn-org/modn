import { messageFor } from '../messages.js';

const CONFLICT = /^(\S+) conflicts with installed \S+ \((\S+)\)$/;

function objects(value) {
  return Array.isArray(value) ? value.filter((item) => item && typeof item === 'object') : [];
}

function nameOf(reference) {
  return reference.split('/').at(-1);
}

function conflictText(line) {
  const [, blocked, installed] = CONFLICT.exec(line) || [];
  return blocked ? `${nameOf(blocked)} does not work with the installed mod ${nameOf(installed)}.` : line;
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
 * required mods that Modn cannot use as they are.
 * @param {Object} report
 * @returns {{code: string, text: string}[]}
 */
export function reasonsOf(report) {
  const blockers = [...objects(report?.plan?.blockers), ...objects(report?.blockers)];
  const conflicts = Array.isArray(report?.conflicts) ? report.conflicts : [];
  return [
    ...blockers.map(({ code }) => ({ code: String(code ?? ''), text: messageFor(code) })),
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
