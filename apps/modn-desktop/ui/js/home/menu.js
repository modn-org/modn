import { createMenu } from '../menu.js';
import { gameLabel } from './data.js';

/**
 * Builds the Add menu and wires the Add button to it.
 * @param {{anchor: HTMLButtonElement,
 *   container: HTMLElement,
 *   listGameIds: () => string[],
 *   onPick: (gameId: string) => void}} options
 * @returns {{close: () => void}}
 */
export function createAddMenu({ anchor, container, listGameIds, onPick }) {
  return createMenu({
    anchor,
    container,
    id: 'modn-home-add-menu',
    label: 'Supported games',
    testId: 'home-add-menu',
    listItems: () =>
      listGameIds().map((gameId) => ({
        label: gameLabel(gameId),
        testId: `home-add-${gameId}`,
        ariaLabel: `Add ${gameLabel(gameId)} from this PC`,
        onPick: () => onPick(gameId),
      })),
  });
}
