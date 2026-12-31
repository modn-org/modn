/**
 * Path text for people: Windows canonical paths drop the verbatim prefix.
 * @param {string} path
 * @returns {string}
 */
export function displayPath(path) {
  if (typeof path !== 'string') {
    return '';
  }
  if (!path.startsWith('\\\\?\\')) {
    return path;
  }
  const rest = path.slice(4);
  return rest.startsWith('UNC\\') ? `\\\\${rest.slice(4)}` : rest;
}

/**
 * The name of a file from an archive, with its invisible characters written
 * out. Some of them reverse the text that follows, so a program can look like
 * another kind of file.
 * @param {*} name
 * @returns {string}
 */
export function visibleName(name) {
  return String(name ?? '').replace(
    /[\p{Cc}\p{Cf}\p{Zl}\p{Zp}]/gu,
    (character) => `<U+${character.codePointAt(0).toString(16).toUpperCase().padStart(4, '0')}>`,
  );
}
