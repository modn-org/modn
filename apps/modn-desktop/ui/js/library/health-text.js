const files = (count) => (count === 1 ? '1 file' : `${count} files`);
const are = (count) => (count === 1 ? 'is' : 'are');

const MOD_TEXT = {
  OWNED_FILE_MISSING: (count) => `${files(count)} ${are(count)} missing from the game.`,
  OWNED_FILE_MODIFIED: (count) => `${files(count)} changed after Modn wrote ${count === 1 ? 'it' : 'them'}.`,
  OWNED_FILE_UNSAFE: (count) => `Modn does not trust the place of ${files(count)}. A link or another kind of entry is there.`,
  OWNED_FILE_UNREADABLE: (count) => `Modn cannot read ${files(count)}.`,
  REQUIRED_PACKAGE_OFF: () => 'This mod is off, but another mod needs it.',
  WINNER_MISMATCH: (count) => `The game does not have ${files(count)} that this mod wins.`,
  SHADOWED_CLAIM_UNRECOVERABLE: (count) =>
    `Another mod covers ${files(count)}, and Modn has no good archive to bring ${count === 1 ? 'it' : 'them'} back.`,
  OTHER_PROFILE_ARCHIVE_MISSING: () =>
    'Another profile uses this mod, but Modn has no archive of it. A switch to that profile fails.',
};

const GAME_TEXT = {
  ARCHIVEXL_NOT_INSTALLED: 'ArchiveXL is missing. Some installed mods need it.',
  CET_NOT_INSTALLED: 'Cyber Engine Tweaks is missing. Mods that need it do not load.',
  CODEWARE_NOT_INSTALLED: 'Codeware is missing. An installed script needs it.',
  CONTENT_ROOT_LINKED: 'The mod folder of this game is a link. Modn does not write there.',
  CONTENT_ROOT_MISSING: 'The mod folder of this game does not exist.',
  CONTENT_ROOT_MOVED: 'The mod folder of this game is in another place than before.',
  CONTENT_ROOT_NOT_DIRECTORY: 'The mod folder of this game is not a folder.',
  CONTENT_ROOT_UNAVAILABLE: 'Modn cannot find the mod folder of this game.',
  CONTENT_ROOT_UNDECLARED: 'The game module does not name the mod folder of this game any more.',
  GENERATED_FILE_DRIFT: 'A file that Modn made for this game changed or is missing.',
  INPUT_LOADER_NOT_INSTALLED: 'Input Loader is missing. An installed mod needs it.',
  LOVELY_LEGACY: 'The game has an old Lovely injector. New mods can fail to load.',
  LOVELY_MISSING: 'Lovely is missing. Mods in the Mods folder do not load.',
  LOVELY_PRESENT: 'Lovely is installed.',
  MODULE_HIDDEN_BY_OFFICIAL: 'Another bucket also has a module for this game. Modn uses the official one.',
  MODULE_POLICY_ERROR: 'The game module could not finish its check.',
  MODULE_SOURCE_UNTRUSTED: 'The game module comes from a bucket that you do not trust for modules.',
  RED4EXT_NOT_INSTALLED: 'RED4ext is missing. Mods that need it do not load.',
  REDMOD_CONTENT_WITHOUT_TOOLS: 'Some mods need the REDmod tools, and the game does not have them.',
  REDMOD_NOT_FOUND: 'The REDmod tools are not installed. Only REDmod mods need them.',
  REDSCRIPT_NOT_INSTALLED: 'redscript is missing. Some installed mods need it.',
  SCAN_IGNORED_GENERATED_LOG: 'Modn skipped log files in the game folder.',
  SCAN_INCOMPLETE: 'Modn could not look at every file of the game.',
  SCAN_UNREADABLE_ENTRY: 'Modn skipped files that it cannot read.',
  SCAN_UNSAFE_ENTRY: 'Modn skipped links in the game folder.',
  TWEAKXL_NOT_INSTALLED: 'TweakXL is missing. Some installed mods need it.',
  UNMANAGED_CONTENT: 'The game has mods or files that Modn did not install. Modn does not change them.',
};

const STORE = 'Get the REDmod tools from the page of the game in your store.';
const RESTORE_FOLDER = 'Restore the folder and its permissions.';
const COPY = 'Copy the diagnostics when you ask for help.';

const NEXT_STEP = {
  OWNED_FILE_UNSAFE: 'Move the link or the folder away.',
  OWNED_FILE_UNREADABLE: 'Close each program that uses the game files.',
  SHADOWED_CLAIM_UNRECOVERABLE: 'Uninstall this mod and install it again.',
  OTHER_PROFILE_ARCHIVE_MISSING:
    'Uninstall this mod, switch to the other profile, and install the mod there.',
  CONTENT_ROOT_LINKED: 'Put a real folder in the place of the link.',
  CONTENT_ROOT_MISSING: 'Restore the folder, or install a mod that uses it.',
  CONTENT_ROOT_MOVED: 'Move the folder back to its earlier place.',
  CONTENT_ROOT_NOT_DIRECTORY: 'Remove the file that is in the place of the folder.',
  CONTENT_ROOT_UNAVAILABLE: RESTORE_FOLDER,
  CONTENT_ROOT_UNDECLARED: COPY,
  GENERATED_FILE_DRIFT: 'Uninstall the mod that needs the file and install it again.',
  LOVELY_LEGACY: 'Remove version.dll from the game folder, and then install Lovely.',
  MODULE_POLICY_ERROR: COPY,
  MODULE_SOURCE_UNTRUSTED: 'Trust the bucket for modules again, or remove the module.',
  REDMOD_CONTENT_WITHOUT_TOOLS: STORE,
  SCAN_INCOMPLETE: COPY,
  SCAN_UNREADABLE_ENTRY: 'Close each program that uses the game files.',
  UNMANAGED_CONTENT: 'Remove these mods as their authors describe, and then install them with Modn.',
};

/** The next step of a finding whose fix needs the mods that Modn cannot list. */
export const UNREAD_MODS = 'Modn could not read the installed mods. Check the game again.';

const UNKNOWN = 'The check found something that this version of Modn cannot explain.';

/**
 * One doctor finding in plain language.
 * @param {import('../api/health.js').Finding} finding
 * @returns {string}
 */
export function findingText({ code, files: count }) {
  const text = Object.hasOwn(MOD_TEXT, code) ? MOD_TEXT[code](count) : null;
  return text ?? (Object.hasOwn(GAME_TEXT, code) ? GAME_TEXT[code] : UNKNOWN);
}

/**
 * What the user can do about a finding that has no button.
 * @param {import('../api/health.js').Finding} finding
 * @returns {string} empty when nothing is necessary
 */
export function nextStepOf({ code, severity }) {
  if (Object.hasOwn(NEXT_STEP, code)) {
    return NEXT_STEP[code];
  }
  const known = Object.hasOwn(MOD_TEXT, code) || Object.hasOwn(GAME_TEXT, code);
  return known || severity === 'info' ? '' : COPY;
}
