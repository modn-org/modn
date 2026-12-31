let waiting = null;
let receiver = null;

/**
 * Gives a found app update to the Updates section, or keeps it until that
 * section is on the screen.
 * @param {{version: string, notes?: string}} update
 */
export function offerUpdate(update) {
  if (receiver) {
    receiver(update);
  } else {
    waiting = update;
  }
}

/** Forgets an update that no section received. */
export function dropUpdateOffer() {
  waiting = null;
}

/**
 * @param {(update: {version: string, notes?: string}) => void} receive
 * @returns {() => void} Stops receiving.
 */
export function receiveUpdateOffers(receive) {
  receiver = receive;
  if (waiting) {
    const update = waiting;
    waiting = null;
    receive(update);
  }
  return () => {
    if (receiver === receive) {
      receiver = null;
    }
  };
}
