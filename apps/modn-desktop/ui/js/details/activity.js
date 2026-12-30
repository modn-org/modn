import { isOperationActive } from '../operation-runtime.js';

/**
 * Follows the operations of one mod page. A page shows a finished write with
 * a reload, but a reload removes every button. So it waits while another
 * operation still needs its progress, its Cancel or its approval question.
 * @param {{reload: () => Promise<void>, onChange: (busy: boolean) => void}} options
 */
export function createActivity({ reload, onChange }) {
  const running = new Set();

  return {
    /** @returns {{onStateChange: Function, onSettled: Function}} the hooks of one operation */
    follow() {
      const owner = {};
      return {
        onStateChange(name) {
          if (isOperationActive(name)) {
            running.add(owner);
          } else {
            running.delete(owner);
          }
          onChange(running.size > 0);
        },
        onSettled() {
          const others = [...running].some((other) => other !== owner);
          return others ? undefined : reload();
        },
      };
    },
    /** Reloads after a write that is not an operation, such as a pin. */
    settled: () => (running.size > 0 ? undefined : reload()),
  };
}
