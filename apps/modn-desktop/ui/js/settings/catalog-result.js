/**
 * What an update of the official catalog did, in one or more sentences.
 * @param {{changed?: boolean, newer_release_needs_modn?: string|null, warnings?: Array<{kind?: string, message?: string}>}} result
 * @returns {string}
 */
export function catalogUpdateText(result) {
  const sentences = [
    result?.changed === false
      ? 'The official main catalog was already up to date.'
      : 'Downloaded the official main catalog.',
  ];
  if (result?.newer_release_needs_modn) {
    sentences.push(
      `A newer catalog needs Modn v${result.newer_release_needs_modn}. Update Modn to get it.`,
    );
  }
  for (const warning of result?.warnings ?? []) {
    sentences.push(
      warning?.kind === 'expired'
        ? 'This catalog has expired. Its publisher asks users not to rely on it.'
        : warning?.message || '',
    );
  }
  return sentences.filter(Boolean).join(' ');
}
