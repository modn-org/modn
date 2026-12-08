/**
 * The DOM view one operation state renders.
 * @param {Object} state
 * @param {string} ariaLabel
 * @returns {{disabled: boolean, text: string, progressHidden: boolean,
 *   percent: number, ariaLabel: string, title?: string}}
 */
export function viewOf(state, ariaLabel) {
  switch (state.name) {
    case 'preparing':
      return {
        disabled: true,
        text: 'Preparing…',
        progressHidden: false,
        percent: 0,
        ariaLabel: `Preparing ${state.idleLabel}`,
      };
    case 'running':
      return {
        disabled: false,
        text: state.detail ? `Cancel · ${state.detail}` : 'Cancel',
        progressHidden: false,
        percent: state.percent,
        ariaLabel: `Cancel ${state.idleLabel}`,
      };
    case 'cancelling':
      return {
        disabled: true,
        text: 'Cancelling…',
        progressHidden: false,
        percent: state.percent,
        ariaLabel: `Cancelling ${state.idleLabel}`,
      };
    case 'finishing':
      return {
        disabled: true,
        text: 'Finishing...',
        progressHidden: false,
        percent: 100,
        ariaLabel: `Finishing ${state.idleLabel}`,
      };
    case 'asking':
    case 'settling':
      return {
        disabled: true,
        text: state.idleLabel,
        progressHidden: true,
        percent: 0,
        ariaLabel,
      };
    case 'blocked':
      return {
        disabled: true,
        text: state.reason,
        progressHidden: true,
        percent: 0,
        ariaLabel: state.reason,
        title: state.reason,
      };
    case 'destroyed':
      return {
        disabled: true,
        text: state.idleLabel,
        progressHidden: true,
        percent: 0,
        ariaLabel,
      };
    default:
      return {
        disabled: state.externalDisabled,
        text: state.idleLabel,
        progressHidden: true,
        percent: 0,
        ariaLabel,
      };
  }
}
