import { cancelThumbnails, loadOnlineImages, onlineMod, openLink } from './api.js';
import { newRunId } from './api/invoke.js';
import { createFactCard, dateNode } from './details/facts.js';
import { detailsHref, element, initials, onViewAbort } from './library/dom.js';
import { staleText } from './library/online.js';
import { onlineMarks } from './library/online-tile.js';
import { lastPageHref } from './library/pages.js';
import { messageFor } from './messages.js';
import { createOnlineActions } from './online/actions.js';
import { showToast } from './toast.js';

const SHOWN_VERSIONS = 10;

function versionList(versions) {
  const section = element('section', 'modn-details__panel');
  section.dataset.testid = 'online-versions';
  section.append(element('h2', 'modn-details__heading', 'Versions'));
  const list = element('ul', 'modn-list');
  for (const { version, released_on: day } of versions.slice(0, SHOWN_VERSIONS)) {
    const row = element('li', 'modn-row');
    row.append(element('span', undefined, version));
    if (day) {
      row.append(dateNode(day));
    }
    list.append(row);
  }
  section.append(list);
  const left = versions.length - SHOWN_VERSIONS;
  if (left > 0) {
    section.append(element('p', 'modn-muted', `And ${left} older ${left === 1 ? 'version' : 'versions'}.`));
  }
  return section;
}

/**
 * The page of one mod on the online mod site of a game.
 * @param {HTMLElement} root
 * @param {{gameId: string, package: string, path: string}} ctx
 * @param {AbortSignal} [signal]
 */
export async function render(root, ctx, signal) {
  const view = element('div', 'modn-view modn-details');
  view.dataset.testid = 'online-mod';
  const back = element('a', 'modn-link modn-details__back', '← Back to the list');
  back.href = lastPageHref(ctx);
  back.dataset.testid = 'online-back';

  const header = element('header', 'modn-view__header modn-details__header');
  const titles = element('div', 'modn-row__text modn-details__titles');
  const title = element('h1', 'modn-details__title', ctx.package);
  const marks = element('div', 'modn-tile__tags');
  const status = element('p', 'modn-status', 'Loading mod…');
  status.dataset.testid = 'online-mod-status';
  status.setAttribute('role', 'status');
  titles.append(title, marks, status);
  header.append(titles);

  const stage = element('div', 'modn-details__stage modn-details__stage--empty');
  const letters = element('span', 'modn-tile__initials', initials(ctx.package));
  letters.setAttribute('aria-hidden', 'true');
  stage.append(letters);
  const bar = element('section', 'modn-card modn-details__bar');
  bar.setAttribute('aria-label', 'This mod');
  bar.hidden = true;
  const actions = createOnlineActions(ctx, signal);
  const about = element('p', 'modn-details__description');
  about.dataset.testid = 'online-mod-description';
  const main = element('div', 'modn-details__main');
  main.append(stage, bar, about);
  const facts = createFactCard();
  const side = element('div', 'modn-details__side');
  side.append(facts.element);
  const layout = element('div', 'modn-details__layout');
  layout.append(main, side);
  view.append(back, header, layout);
  root.append(view);

  function showBar({ entry, provider }) {
    const rest = entry.catalog
      ? `. The bucket ${entry.catalog.bucket} has this mod too. A new install comes from there.`
      : '.';
    const note = element(
      'p',
      'modn-details__state',
      `Modn does not review the mods of ${provider.name}${rest}`,
    );
    note.dataset.testid = 'online-mod-note';
    const links = element('div', 'modn-actions modn-details__actions');
    if (entry.catalog) {
      const link = element('a', 'modn-button', `Open ${entry.catalog.name}`);
      link.href = detailsHref(ctx, entry.catalog.mod);
      link.dataset.testid = 'online-open-catalog';
      links.append(link);
    }
    const open = element('button', 'modn-button modn-button--secondary', `Open on ${provider.name}`);
    open.type = 'button';
    open.dataset.testid = 'online-open-site';
    open.addEventListener('click', () => {
      openLink({ url: entry.page_url }).catch((error) => showToast(messageFor(error)));
    });
    links.append(actions.buttons, open);
    const text = element('div', 'modn-row__text modn-details__state');
    text.append(actions.state, note, actions.status);
    bar.replaceChildren(text, links);
    bar.hidden = false;
  }

  async function showImage({ image_url: url, name }) {
    if (!url) {
      return;
    }
    const batchId = newRunId();
    onViewAbort(signal, () => {
      cancelThumbnails({ batchId }).catch(() => {});
    });
    const files = await loadOnlineImages({ gameId: ctx.gameId, urls: [url], batchId })
      .catch(() => []);
    if (files.length === 0) {
      return;
    }
    const image = element('img', 'modn-details__image');
    image.alt = `${name} image`;
    image.addEventListener('load', () => {
      stage.classList.remove('modn-details__stage--empty');
      stage.replaceChildren(image);
    });
    image.src = files[0].src;
  }

  try {
    const page = await onlineMod(ctx);
    if (signal?.aborted) {
      return;
    }
    const { entry, provider, versions } = page;
    title.textContent = entry.name;
    letters.textContent = initials(entry.name);
    marks.append(...onlineMarks(entry));
    status.textContent = staleText(page.stale_seconds, provider.name);
    about.textContent = page.description
      || entry.summary
      || `The author gives no description on ${provider.name}.`;
    showBar(page);
    void actions.show(page);
    if (versions.length > 0) {
      main.append(versionList(versions));
    }
    facts.show([
      ['Author', entry.author],
      ['Version', entry.version],
      ['Updated', entry.updated_on && dateNode(entry.updated_on)],
      ['Downloads', entry.downloads !== null && entry.downloads.toLocaleString()],
      ['Rating', entry.rating !== null && entry.rating.toLocaleString()],
      ['Categories', entry.categories.map((name) => element('span', 'modn-tag', name))],
      ['Source', provider.name],
    ]);
    void showImage(entry);
  } catch (error) {
    if (!signal?.aborted) {
      status.textContent = messageFor(error);
      status.classList.add('modn-status--error');
    }
  }
}
