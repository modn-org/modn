import { autoImages, cancelThumbnails, loadThumbnails } from '../api.js';
import { newRunId } from '../api/invoke.js';
import { element } from './dom.js';

const BATCH_SIZE = 8;
const PARALLEL_BATCHES = 2;
const VIEWPORT_MARGIN = '400px 0px';

function keyOf(model) {
  return `${model.bucket}/${model.modId}`;
}

/**
 * Loads the first image of each tile near the viewport and puts it in place
 * of the initials. It asks for nothing when automatic images are off.
 * @param {{gameId: string}} ctx
 */
export function createThumbnails(ctx) {
  const loaded = new Map();
  const failed = new Set();
  const batches = new Map();
  let tiles = new Map();
  let waiting = new Map();
  let observer = null;
  let closed = false;

  function show(key) {
    const tile = tiles.get(key);
    if (tile) {
      tile.art.replaceChildren(loaded.get(key));
    }
  }

  function receive(key, src) {
    const image = element('img', 'modn-tile__image');
    image.alt = '';
    image.addEventListener('load', () => {
      loaded.set(key, image);
      show(key);
    });
    image.addEventListener('error', () => failed.add(key));
    image.src = src;
  }

  function isBusy(key) {
    return [...batches.values()].some((models) => models.has(key));
  }

  async function runBatch(models) {
    const batchId = newRunId();
    batches.set(batchId, models);
    const missing = new Set(models.keys());
    try {
      const files = await loadThumbnails({
        gameId: ctx.gameId,
        mods: [...models.values()].map(({ bucket, modId }) => ({ bucket, modId })),
        batchId,
      });
      if (closed) {
        return;
      }
      for (const file of files) {
        const key = keyOf(file);
        if (missing.delete(key)) {
          receive(key, file.src);
        }
      }
    } catch {
      return;
    } finally {
      batches.delete(batchId);
      missing.forEach((key) => failed.add(key));
      pump();
    }
  }

  function pump() {
    while (!closed && waiting.size > 0 && batches.size < PARALLEL_BATCHES) {
      const models = new Map([...waiting].slice(0, BATCH_SIZE));
      for (const key of models.keys()) {
        waiting.delete(key);
      }
      void runBatch(models);
    }
  }

  function onVisibility(entries) {
    const byArt = new Map([...tiles.values()].map((tile) => [tile.art, tile.model]));
    for (const entry of entries) {
      const model = byArt.get(entry.target);
      if (!model) {
        continue;
      }
      const key = keyOf(model);
      if (!entry.isIntersecting) {
        waiting.delete(key);
      } else if (!loaded.has(key) && !failed.has(key) && !isBusy(key)) {
        waiting.set(key, model);
      }
    }
    pump();
  }

  autoImages()
    .then(({ enabled }) => {
      if (enabled !== true || closed) {
        return;
      }
      observer = new IntersectionObserver(onVisibility, { rootMargin: VIEWPORT_MARGIN });
      tiles.forEach((tile) => observer.observe(tile.art));
    })
    .catch(() => {});

  return {
    /** Forgets the tiles of the previous grid and keeps the loaded images. */
    reset() {
      observer?.disconnect();
      tiles = new Map();
      waiting = new Map();
    },
    /**
     * @param {import('./data.js').LibraryModel} model
     * @param {HTMLElement} art
     */
    watch(model, art) {
      if (!model.hasImage) {
        return;
      }
      const key = keyOf(model);
      tiles.set(key, { model, art });
      if (loaded.has(key)) {
        show(key);
      } else {
        observer?.observe(art);
      }
    },
    destroy() {
      closed = true;
      observer?.disconnect();
      waiting.clear();
      for (const batchId of batches.keys()) {
        cancelThumbnails({ batchId }).catch(() => {});
      }
    },
  };
}
