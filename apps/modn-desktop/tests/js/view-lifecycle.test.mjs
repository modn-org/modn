import assert from 'node:assert/strict';
import test from 'node:test';

import { render as renderDetails } from '../../ui/js/details.js';
import { createMediaSection } from '../../ui/js/details/media.js';
import { render as renderLibrary } from '../../ui/js/library.js';
import {
  deferred,
  findAllByClass,
  findByTestId,
  flush,
  installDom,
  installWindow,
} from './support/fake-dom.mjs';

function appDocument() {
  const document = installDom();
  const mount = document.createElement('div');
  mount.id = 'modn-view';
  document.body.append(mount);
  const themeHost = document.createElement('div');
  themeHost.id = 'modn-theme-host';
  document.body.append(themeHost);
}

function appWindow(invoke) {
  const listeners = [];
  const installed = installWindow({ invoke });
  installed.window.location = { hash: '' };
  installed.window.addEventListener = (type, listener) => {
    if (type === 'hashchange') {
      listeners.push(listener);
    }
  };
  return {
    ...installed,
    navigate(hash) {
      installed.window.location.hash = hash;
      for (const listener of listeners) {
        listener();
      }
    },
  };
}

test('a route change aborts the previous view before the next one mounts', async () => {
  appDocument();
  const session = appWindow(async (command) => {
    if (command === 'list_games') {
      return [];
    }
    if (command === 'detect_games') {
      return { installations: [] };
    }
    if (command === 'nxm_handler_status') {
      return { handler: 'unset' };
    }
    if (command === 'take_nxm_links') {
      return [];
    }
    return {};
  });

  const app = await import('../../ui/js/app.js');
  await flush();

  const home = app.currentViewSignal();
  assert.ok(home, 'the home route owns a view signal');
  assert.equal(home.aborted, false, 'a mounted view is not aborted');

  session.navigate('#/game/demo?path=C%3A%2Fgames%2Fdemo');
  await flush();

  assert.equal(home.aborted, true, 'the outgoing view is aborted before the next mounts');
  const library = app.currentViewSignal();
  assert.ok(library && library !== home, 'the next route owns a fresh signal');
  assert.equal(library.aborted, false, 'the mounted view keeps its signal alive');
});

test('library clears its search timer and operation buttons when the view aborts', async () => {
  installDom();
  const { timers } = installWindow({
    invoke: async (command) => {
      if (command === 'list_installations') {
        return [{ game_id: 'demo', path: 'C:/game' }];
      }
      if (command === 'catalog') {
        return [{ id: 'alpha', bucket: 'main', name: 'Alpha', version: '1.0' }];
      }
      if (command === 'list_packages') {
        return [];
      }
      return {};
    },
  });
  const root = document.createElement('div');
  const controller = new AbortController();
  await renderLibrary(root, { gameId: 'demo', path: 'C:/game' }, controller.signal);

  assert.ok(findByTestId(root, 'library-search'), 'the search box is mounted');
  const buttonLabels = () =>
    findAllByClass(root, 'modn-op__button').map((node) => node.getAttribute('aria-label'));
  assert.ok(buttonLabels().includes('Install Alpha'), 'the grid owns an Install button');

  const search = findByTestId(root, 'library-search');
  search.value = 'alp';
  for (const listener of search.listeners.get('input') || []) {
    listener();
  }
  assert.equal(timers.size, 1, 'typing schedules one debounced refresh');

  controller.abort();
  assert.equal(timers.size, 0, 'the abort clears the pending refresh');
  assert.equal(findByTestId(root, 'library-install-archive'), null, 'the archive button is gone');
  assert.ok(!buttonLabels().includes('Install Alpha'), 'the tile operation is destroyed');
});

test('an aborted library stops watching its tiles for images', async () => {
  installDom();
  const observed = new Set();
  globalThis.IntersectionObserver = class {
    observe(target) {
      observed.add(target);
    }
    disconnect() {
      observed.clear();
    }
  };
  installWindow({
    invoke: async (command) => {
      if (command === 'list_installations') {
        return [{ game_id: 'demo', path: 'C:/game' }];
      }
      if (command === 'catalog') {
        const media = [{ url: 'https://example.invalid/a.png' }];
        return [{ id: 'alpha', bucket: 'main', name: 'Alpha', version: '1.0', media }];
      }
      if (command === 'auto_images') {
        return { enabled: true };
      }
      return command === 'list_packages' ? [] : {};
    },
  });
  const root = document.createElement('div');
  const controller = new AbortController();
  await renderLibrary(root, { gameId: 'demo', path: 'C:/game' }, controller.signal);
  await flush();
  assert.equal(observed.size, 1);
  controller.abort();
  assert.equal(observed.size, 0);
});

test('a failed archive pick returns the library install button to idle', async () => {
  installDom();
  installWindow({
    invoke: async (command) => {
      if (command === 'list_installations') {
        return [{ game_id: 'demo', path: 'C:/game' }];
      }
      if (command === 'catalog' || command === 'list_packages') {
        return [];
      }
      if (command === 'pick_archive') {
        throw new Error('picker failed');
      }
      return {};
    },
  });
  const root = document.createElement('div');
  await renderLibrary(root, { gameId: 'demo', path: 'C:/game' }, new AbortController().signal);
  const install = findByTestId(root, 'library-install-archive');
  install.click();
  await flush();
  assert.equal(install.dataset.state, 'idle', 'a failed prepare must not leave the button preparing');
  assert.equal(install.disabled, false, 'the button is usable again after a failed prepare');
  assert.equal(install.textContent, 'Install archive');
});

test('aborting the library drops a pending pack choice before it imports', async () => {
  installDom();
  const chosen = deferred();
  const calls = [];
  installWindow({
    invoke: async (command) => {
      calls.push(command);
      if (command === 'list_installations') {
        return [{ game_id: 'demo', path: 'C:/game' }];
      }
      if (command === 'catalog' || command === 'list_packages') {
        return [];
      }
      if (command === 'pick_pack') {
        return chosen.promise;
      }
      return {};
    },
  });
  const root = document.createElement('div');
  const controller = new AbortController();
  await renderLibrary(root, { gameId: 'demo', path: 'C:/game' }, controller.signal);
  findByTestId(root, 'library-import-pack').click();
  await flush();
  controller.abort();
  chosen.resolve('C:/packs/setup.json');
  await flush();
  assert.ok(!calls.includes('import_pack'), 'an aborted view must not import the chosen pack');
  assert.equal(findByTestId(root, 'library-import-pack'), null, 'the pack button is destroyed');
});

test('an aborted library closes a pending suggestion approval and ignores Allow', async () => {
  installDom();
  const calls = [];
  installWindow({
    invoke: async (command) => {
      calls.push(command);
      if (command === 'list_installations') {
        return [{ game_id: 'demo', path: 'C:/game' }];
      }
      if (command === 'catalog' || command === 'list_packages') {
        return [];
      }
      if (command === 'collection_suggestion') {
        return {
          suggestion: {
            bucket: 'main',
            id: 'essentials',
            name: 'Essentials',
            mods: [{ id: 'lovely', name: 'Lovely', native_injector: true }],
          },
        };
      }
      if (command === 'install_collection') {
        throw {
          code: 'APPROVAL_REQUIRED',
          approval: { nativeInjector: true, executables: [], complete: true },
        };
      }
      return {};
    },
  });
  const root = document.createElement('div');
  const controller = new AbortController();
  await renderLibrary(root, { gameId: 'demo', path: 'C:/game' }, controller.signal);
  const install = findByTestId(root, 'suggestion-install');
  install.click();
  await flush();
  const allow = findByTestId(document.body, 'ask-allow');
  assert.ok(allow, 'the refusal opens an approval prompt');
  controller.abort();
  assert.equal(findByTestId(document.body, 'ask-allow'), null, 'the abort closes the prompt');
  allow.click();
  await flush();
  assert.equal(
    calls.filter((command) => command === 'install_collection').length,
    1,
    'Allow after navigation starts no install',
  );
});

test('a suggestion install keeps its completion toast and Undo', async () => {
  installDom();
  let installed = false;
  installWindow({
    invoke: async (command) => {
      if (command === 'list_installations') {
        return [{ game_id: 'demo', path: 'C:/game' }];
      }
      if (command === 'catalog') {
        return [];
      }
      if (command === 'list_packages') {
        return installed ? [{ id: 'pkg-lovely', mod_id: 'lovely' }] : [];
      }
      if (command === 'collection_suggestion') {
        return {
          suggestion: {
            bucket: 'main',
            id: 'essentials',
            name: 'Essentials',
            mods: [{ id: 'lovely', name: 'Lovely' }],
          },
        };
      }
      if (command === 'install_collection') {
        installed = true;
        return { operationId: 'op-1' };
      }
      return {};
    },
  });
  const root = document.createElement('div');
  await renderLibrary(root, { gameId: 'demo', path: 'C:/game' }, new AbortController().signal);
  findByTestId(root, 'suggestion-install').click();
  await flush();
  const toast = findByTestId(document.body, 'toast');
  assert.ok(toast, 'the successful install shows a completion toast');
  assert.match(toast.textContent, /Install done/);
  assert.ok(findByTestId(document.body, 'toast-undo'), 'the toast offers Undo');
  assert.equal(findByTestId(root, 'collection-suggestion'), null, 'the answered sheet is gone');
  assert.equal(findByTestId(root, 'suggestion-install'), null, 'its install button is destroyed');
});

test('an aborted library closes a pending collection approval and ignores Allow', async () => {
  installDom();
  const calls = [];
  installWindow({
    invoke: async (command) => {
      calls.push(command);
      if (command === 'list_installations') {
        return [{ game_id: 'demo', path: 'C:/game' }];
      }
      if (command === 'list_collections') {
        return [{ bucket: 'friends', id: 'extras', name: 'Extras', mods: ['c'] }];
      }
      if (command === 'collection_suggestion') {
        return {};
      }
      if (command === 'catalog' || command === 'list_packages') {
        return [];
      }
      if (command === 'install_collection') {
        throw {
          code: 'APPROVAL_REQUIRED',
          approval: { nativeInjector: true, executables: [], complete: true },
        };
      }
      return {};
    },
  });
  const root = document.createElement('div');
  const controller = new AbortController();
  await renderLibrary(root, { gameId: 'demo', path: 'C:/game' }, controller.signal);
  findByTestId(root, 'collection-install-friends-extras').click();
  await flush();
  const allow = findByTestId(document.body, 'ask-allow');
  assert.ok(allow, 'the refusal opens an approval prompt');
  controller.abort();
  assert.equal(findByTestId(document.body, 'ask-allow'), null, 'the abort closes the prompt');
  allow.click();
  await flush();
  assert.equal(
    calls.filter((command) => command === 'install_collection').length,
    1,
    'Allow after navigation starts no install',
  );
});

test('a details view drops an in-flight load once its route aborts', async () => {
  installDom();
  const pending = deferred();
  installWindow({
    invoke: async (command) => {
      if (command === 'catalog' || command === 'list_packages') {
        return pending.promise;
      }
      return {};
    },
  });
  const root = document.createElement('div');
  const controller = new AbortController();
  const rendered = renderDetails(
    root,
    { gameId: 'demo', modId: 'alpha', path: 'C:/game' },
    controller.signal,
  );
  await flush();
  controller.abort();
  pending.resolve([]);
  await rendered;

  const meta = findByTestId(root, 'details-meta');
  assert.ok(meta, 'the details header is mounted');
  assert.equal(meta.textContent, '', 'an aborted load writes no model');
  assert.equal(
    findAllByClass(root, 'modn-op').length,
    0,
    'no operation button is created after the abort',
  );
});

test('an empty media answer states that the mod has no images', async () => {
  installDom();
  installWindow({
    invoke: async (command) => (command === 'load_media' ? [] : {}),
  });
  const media = createMediaSection({ gameId: 'demo', modId: 'alpha' });
  media.show({ media: ['image-1'] });
  const show = findByTestId(media.element, 'show-media');
  show.click();
  await flush();

  assert.equal(show.hidden, true, 'the download button retires after the answer');
  const note = findByTestId(media.element, 'media-note');
  assert.match(note.textContent, /No images available/);
  const gallery = media.element.children[1];
  assert.equal(gallery.childElementCount, 0, 'the gallery stays empty');
});
