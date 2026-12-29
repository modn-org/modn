import { collectionSuggestion } from '../api.js';
import { element } from './dom.js';
import { absentMods, createSuggestionSheet } from './suggestion.js';

export function createSuggestionHost(ctx, { hooks, launchUndo, hasPackages, onAnswered, signal }) {
  const host = element('div');
  let sheet = null;

  async function check() {
    if (signal?.aborted) {
      return;
    }
    sheet?.dismiss();
    sheet = null;
    host.replaceChildren();
    if (hasPackages()) {
      return;
    }
    let answer = null;
    try {
      answer = await collectionSuggestion({ gameId: ctx.gameId, path: ctx.path });
    } catch {
      answer = null;
    }
    if (signal?.aborted) {
      return;
    }
    const offer = answer && answer.suggestion;
    if (!offer || absentMods(offer).length === 0) {
      return;
    }
    sheet = createSuggestionSheet(offer, ctx, {
      hooks,
      launchUndo,
      onAnswered: async () => {
        await onAnswered();
        await check();
      },
    });
    host.append(sheet.element);
  }

  return { element: host, check, destroy: () => sheet?.destroy() };
}
