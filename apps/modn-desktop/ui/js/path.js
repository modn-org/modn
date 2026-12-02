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
