const FALLBACK = 'Something went wrong. Try again, or copy diagnostics from Mod details.';

const MESSAGES = {
  BACKEND_FAILED: 'Modn could not start the operation. Check the backend path.',
  BACKEND_TIMEOUT: 'The operation took too long. Check diagnostics before trying again.',
  BACKEND_OUTPUT_TRUNCATED_AFTER_COMMIT: 'Done. Refresh to see the result.',
  PLAN_BLOCKED: 'Modn blocked this operation. The Files tab of the mod shows the reason.',
  PLAN_STALE: 'The plan changed since it was made. Run the operation again.',
  CONFLICT:
    'A file in the game is in the way. Another mod has it, or it changed. The game check beside Play names a mod with changed files.',
  PACKAGE_NEEDED: 'Another mod depends on this package.',
  PACKAGE_PINNED: 'This package is pinned and cannot change.',
  DEPENDENCY_MISSING: 'A required mod is missing.',
  ALREADY_INSTALLED: 'This package is already installed.',
  ARCHIVE_INVALID: 'Modn cannot read this archive.',
  ARCHIVE_REQUIRED: 'Choose an archive first.',
  DIGEST_MISMATCH: 'The archive changed. Choose it again.',
  MOD_NOT_FOUND: 'Modn could not find this mod.',
  PACKAGE_NOT_FOUND: 'Modn could not find this installed package.',
  AMBIGUOUS_TARGET: 'Several mods match. Choose a more exact name.',
  APPROVAL_REQUIRED: 'This change needs your approval.',
  NATIVE_INJECTOR_NOT_ALLOWED: 'This mod runs native code and needs your approval.',
  PROFILE_ACTIVE: 'This profile is active. Switch to another profile first.',
  PROFILE_ARCHIVE_MISSING:
    'Modn has no archive of a mod that this change needs. Uninstall that mod and install it again. If the change is about another mod, make it between these two steps.',
  PROFILE_DRIFT:
    'A file in the game is not the one that Modn expects. The game check beside Play can repair the file of a mod. Move away a file that Modn did not write.',
  PROFILE_EXISTS: 'A profile with this name exists. Choose another name.',
  PROFILE_FAILED: 'Modn could not change the profile.',
  PROFILE_LAST: 'An installation needs at least one profile.',
  PROFILE_NOT_FOUND: 'Modn could not find this profile.',
  PENDING_TRANSACTION: 'An earlier operation needs recovery.',
  LAUNCH_RECOVERY_PENDING: 'Recovery must finish before Modn can launch the game.',
  RECOVER_FAILED: 'Modn could not recover the earlier operation.',
  GAME_NOT_SELECTED: 'Choose one installation first.',
  GAME_FAILED: 'Modn could not use this game installation.',
  LAUNCH_INSTALLATION_UNREGISTERED: 'This installation is no longer registered.',
  LAUNCH_INSTALLATION_INVALID: 'Modn cannot launch this installation.',
  LAUNCH_GAME_MISMATCH: 'The selected installation belongs to another game.',
  LAUNCH_TARGET_UNAVAILABLE: 'Modn could not find the game executable.',
  LAUNCH_TARGET_UNSAFE: 'Modn refused to launch an unsafe or missing game target.',
  LAUNCH_START_FAILED: 'Modn could not start the game.',
  PLAY_FAILED: 'Modn could not launch the game.',
  CANCELLED: 'The operation was cancelled.',
  STATE_ERROR: 'Modn could not read or write its manager state.',
  STATE_SCHEMA_MISMATCH:
    'Your Modn state database was created by another version of Modn. Move state.sqlite aside to start fresh, or check log.txt for details.',
  IO_ERROR: 'Modn could not read or write a file.',
  GAME_MODULE_ERROR: 'The game module failed.',
  DOWNLOAD_FAILED: 'Modn could not download this archive. Check your connection or Nexus sign-in.',
  AUTH_FAILED: 'Modn could not authenticate with Nexus Mods. Check your Nexus API key.',
  NEXUS_SSO_UNAVAILABLE: 'Modn could not reach Nexus Mods sign-in. Check your internet connection and try again.',
  NEXUS_SSO_TIMEOUT: 'Nexus Mods sign-in timed out before approval finished. Try again.',
  NEXUS_SSO_REJECTED: 'Nexus Mods refused the sign-in request. Try again.',
  CACHE_FAILED: 'Modn could not read or clean the download cache.',
  BUCKET_FAILED: 'Modn could not read the mod catalog. Update buckets and try again.',
  CATALOG_UNREACHABLE: 'Modn could not reach this mod catalog. Check your internet connection and try again.',
  CATALOG_ROLLBACK: 'Modn refused an older catalog revision to protect against rollback.',
  CATALOG_SEQUENCE_CONFLICT: 'Modn refused a conflicting catalog revision.',
  GIT_SOURCE_FETCH_FAILED: 'Modn could not fetch this mod from Git. Make sure Git is installed and check your connection.',
  GIT_SOURCE_COMMIT_MISMATCH: 'The downloaded Git revision did not match the catalog pin.',
  GIT_SOURCE_UNSUPPORTED_ENTRY: 'The Git repository contains an entry Modn cannot install.',
  ADOPT_FAILED: 'Modn could not adopt the existing files into managed state.',
  MEDIA_INVALID: 'A preview image failed validation and could not be loaded.',
  COLLECTION_NOT_FOUND: 'Modn could not find this collection in the catalog.',
  PACK_SIGNATURE_INVALID: 'This modpack signature could not be verified.',
  PROVIDER_ANSWER_INVALID: 'The mod site sent an answer that Modn cannot read. Try again later.',
  PROVIDER_UNAVAILABLE: 'The mod site does not answer. Check your connection and try again.',
  PROVIDER_UNSUPPORTED: 'Modn knows no online mod site for this game.',
  SEARCH_FAILED: 'Modn could not search the catalog.',
  PIN_FAILED: 'Modn could not update the pin state for this package.',
  INVALID_ARGUMENTS: 'Modn rejected invalid parameters for this operation.',
  UPDATE_BUSY: 'Modn is busy. Wait for the current operation to finish before updating.',
  UPDATE_PROGRAM_RUNNING:
    'A Modn command runs outside this window, such as modn in a terminal. Close it and try again.',
  APP_UPDATING: 'Modn is installing an app update and restarts soon.',
  APP_BUSY: 'Modn is working on another operation. Wait for it to finish and try again.',
  UPDATE_CHECK_FAILED: 'Modn could not check for updates. Check your connection and try again.',
  APP_UPDATE_FAILED: 'Modn could not install the app update. Try again.',
  LIST_FAILED: 'Modn could not list owned packages.',
  INSTALL_FAILED: 'The install did not finish.',
  UNINSTALL_FAILED: 'The uninstall did not finish.',
  UPDATE_FAILED: 'The update did not finish.',
  HISTORY_FAILED: 'Modn could not read the operation history.',
  UNDO_NOT_FOUND: 'That operation is no longer available.',
  UNDO_CONFLICT: 'A newer operation blocks this undo.',
  UNDO_SOURCE_MANUAL:
    'Modn has no copy of the archive of this mod, so it cannot undo this. Install the mod from its file again.',
  UNDO_FAILED: 'The undo did not finish.',
  DOCTOR_FAILED: 'Modn could not read diagnostics.',
  CLIPBOARD_FAILED: 'Modn could not copy diagnostics to the clipboard.',
  LOG_OPEN_FAILED: 'Modn could not open the diagnostics log folder.',
  LINK_OPEN_FAILED: 'Modn could not open this link.',
  NXM_EXPIRED: 'Modn no longer holds that Nexus link. Click it again on Nexus Mods.',
  NXM_INVALID: 'This Nexus link is invalid or expired. Get a new one from Nexus Mods.',
  NXM_UNMATCHED: 'Modn could not match this Nexus link to a game or a catalog mod.',
  NXM_OLDER_RELEASE: 'This Nexus link is for an older release. Use the link of the current file.',
  NXM_NO_INSTALLATION: 'Add the game for this Nexus link first.',
  NXM_NO_GAME: 'This Nexus link is for a game Modn does not know yet. Load its game module first.',
};

/**
 * Maps a stable backend code to one short sentence. Unknown codes and raw
 * text fall back to a generic message; CLI output is never shown.
 * @param {{code?: string}|string|null} error
 * @returns {string}
 */
export function messageFor(error) {
  const code = error && typeof error === 'object' ? error.code : error;
  if (typeof code === 'string' && Object.prototype.hasOwnProperty.call(MESSAGES, code)) {
    return MESSAGES[code];
  }
  return FALLBACK;
}
