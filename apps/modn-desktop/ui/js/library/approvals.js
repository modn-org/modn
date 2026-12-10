function plannedUncoveredIn(value) {
  if (!value || typeof value !== 'object') {
    return null;
  }
  const approval = value.approval;
  if (approval && typeof approval === 'object' && approval.uncovered && typeof approval.uncovered === 'object') {
    return approval.uncovered;
  }
  return null;
}

function executablePaths(items) {
  if (!Array.isArray(items)) {
    return [];
  }
  return items.filter((path) => typeof path === 'string' && path.length > 0);
}

/**
 * @param {unknown} err
 * @param {string} code
 * @param {(() => Promise<Object|null>)|null} plan
 * @returns {Promise<{native: boolean, executables: string[]}>}
 */
export async function approvalsFrom(err, code, plan) {
  const refusal = err && typeof err === 'object' && err.approval && typeof err.approval === 'object'
    ? err.approval
    : null;
  let native = (refusal ? refusal.nativeInjector === true : false)
    || code === 'NATIVE_INJECTOR_NOT_ALLOWED';
  let executables = refusal ? executablePaths(refusal.executables) : [];
  if (refusal && refusal.complete === true && (!native || executables.length > 0)) {
    return { native, executables };
  }
  if (plan) {
    let planned = null;
    try {
      planned = plannedUncoveredIn(await plan());
    } catch {
      planned = null;
    }
    if (planned) {
      native = native || planned.native_injector === true;
      const merged = new Set(executables);
      for (const path of executablePaths(planned.executables)) {
        merged.add(path);
      }
      executables = [...merged];
    }
  }
  return { native, executables };
}
