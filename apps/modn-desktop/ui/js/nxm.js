import { listInstallations, onNxmLink } from './api.js';
import { dismissNxm, resolveNxm, takeNxmLinks } from './api/nxm.js';
import { messageFor } from './messages.js';
import { showToast } from './toast.js';

/**
 * Where a resolved Nexus link goes: the details screen of its current
 * catalog release on the game's first installation, with the link handle.
 * An uncataloged link (`matches: []`) goes to that game's library instead,
 * where the handle opens the direct-install review.
 * @param {{handle: string, game?: string|null,
 *   matches: {game: string, mod: string, current: boolean}[]}} resolution
 * @param {{path: string}[]} installations of the matched game
 * @returns {{href: string}|{code: string}}
 */
export function routeFor(resolution, installations) {
  const release = resolution.matches.find((match) => match.current);
  if (!release) {
    if (resolution.matches.length === 0) {
      if (!resolution.game) {
        return { code: 'NXM_NO_GAME' };
      }
      if (installations.length === 0) {
        return { code: 'NXM_NO_INSTALLATION' };
      }
      const direct = new URLSearchParams({
        path: installations[0].path,
        nxm: resolution.handle,
      });
      return { href: `#/game/${encodeURIComponent(resolution.game)}?${direct}` };
    }
    return { code: 'NXM_OLDER_RELEASE' };
  }
  if (installations.length === 0) {
    return { code: 'NXM_NO_INSTALLATION' };
  }
  const query = new URLSearchParams({ path: installations[0].path, nxm: resolution.handle });
  return {
    href: `#/game/${encodeURIComponent(release.game)}/mod/${encodeURIComponent(release.mod)}?${query}`,
  };
}

/** The message code for a failed resolution. */
export function failureCode(error) {
  const code = error && typeof error === 'object' ? error.code : error;
  if (code === 'INVALID_ARGUMENTS') {
    return 'NXM_INVALID';
  }
  if (code === 'MOD_NOT_FOUND') {
    return 'NXM_UNMATCHED';
  }
  return code;
}

/**
 * Open each clicked link that the desktop holds, now and when a new one arrives.
 * @param {{api?: object, navigate?: (href: string) => void, toast?: (message: string) => void}} [deps]
 */
export async function startNxmRouting({
  api = { dismissNxm, listInstallations, onNxmLink, resolveNxm, takeNxmLinks },
  navigate = (href) => {
    window.location.hash = href;
  },
  toast = showToast,
} = {}) {
  let draining = Promise.resolve();
  const drain = () => {
    draining = draining
      .then(async () => {
        const handles = await api.takeNxmLinks();
        for (const handle of handles) {
          await open(handle);
        }
      })
      .catch(() => toast(messageFor('NXM_EXPIRED')));
    return draining;
  };
  async function open(handle) {
    try {
      const resolution = await api.resolveNxm({ handle });
      const release = resolution.matches.find((match) => match.current);
      const game = release ? release.game : resolution.game;
      const installations = game ? await api.listInstallations({ gameId: game }) : [];
      const route = routeFor(resolution, installations);
      if (route.href) {
        navigate(route.href);
        return;
      }
      toast(messageFor(route.code));
    } catch (error) {
      toast(messageFor(failureCode(error)));
    }
    try {
      await api.dismissNxm({ handle });
    } catch {
      toast(messageFor('NXM_EXPIRED'));
    }
  }
  await api.onNxmLink(() => {
    void drain();
  });
  return drain();
}
