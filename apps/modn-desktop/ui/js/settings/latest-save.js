/**
 * Saves one value at a time. A value chosen during a save waits, and only the
 * newest one is saved next, so its control stays enabled and keeps the focus.
 * @template T
 * @param {{save: (value: T) => Promise<any>, onSaved: (answer: any, value: T) => void, onSettled: (error: any) => void}} options
 *   `onSettled` runs after the last save, with its error or `null`.
 * @returns {(value: T) => Promise<void>}
 */
export function createLatestSave({ save, onSaved, onSettled }) {
  let next = null;
  let running = false;
  return async (value) => {
    next = { value };
    if (running) {
      return;
    }
    running = true;
    let failure = null;
    while (next) {
      const current = next.value;
      next = null;
      failure = null;
      try {
        onSaved(await save(current), current);
      } catch (error) {
        failure = error;
      }
    }
    running = false;
    onSettled(failure);
  };
}
