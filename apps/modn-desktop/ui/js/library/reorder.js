const EDGE = 64;
const SPEED = 0.6;
const DROP_BEFORE = 'modn-priority__item--drop';
const DROP_AFTER = 'modn-priority__item--drop-end';

/**
 * The place of a dropped item: before the first item whose middle is below
 * the pointer.
 * @param {number[]} middles the middle of each item, from the top
 * @param {number} from the place of the dragged item
 * @param {number} y
 * @returns {number} the place after the move
 */
export function dropPlace(middles, from, y) {
  const next = middles.findIndex((middle) => middle > y);
  const before = next < 0 ? middles.length : next;
  return before > from ? before - 1 : before;
}

/**
 * Puts an item at a new place in its list and keeps the focus inside it.
 * @param {HTMLElement} list
 * @param {HTMLElement} item
 * @param {number} to
 */
export function placeItem(list, item, to) {
  const { activeElement } = document;
  const focused = item.contains(activeElement);
  const others = [...list.children].filter((child) => child !== item);
  const next = others[to] ?? null;
  if (list.moveBefore) {
    list.moveBefore(item, next);
  } else {
    list.insertBefore(item, next);
  }
  if (focused) {
    activeElement.focus({ preventScroll: true });
  }
}

/**
 * Lets the user drag an item by its handle to another place in one list. The
 * item follows the pointer, and a line shows where it lands. Escape cancels.
 * @param {HTMLElement} list
 * @param {{canMove: () => boolean, onMove: (item: HTMLElement, to: number) => void}} options
 * @returns {{watch: (handle: HTMLElement, item: HTMLElement) => void, cancel: () => void}}
 */
export function createReorder(list, { canMove, onMove }) {
  let drag = null;

  function middles() {
    return [...list.children].map((item) => {
      const { top, height } = item.getBoundingClientRect();
      const shift = item === drag.item ? drag.shift : 0;
      return top + height / 2 - shift;
    });
  }

  function clearMarks() {
    for (const item of list.children) {
      item.classList.remove(DROP_BEFORE, DROP_AFTER);
    }
  }

  function update() {
    const items = [...list.children];
    const place = middles();
    drag.shift = drag.y - drag.grip - place[drag.from];
    drag.item.style.translate = `0 ${drag.shift}px`;
    drag.to = dropPlace(place, drag.from, drag.y);
    clearMarks();
    if (drag.to < drag.from) {
      items[drag.to].classList.add(DROP_BEFORE);
    } else if (drag.to > drag.from) {
      items[drag.to].classList.add(DROP_AFTER);
    }
  }

  function scroll(time) {
    const past = Math.min(drag.y - EDGE, 0) + Math.max(drag.y - window.innerHeight + EDGE, 0);
    if (past !== 0) {
      const share = Math.max(-1, Math.min(1, past / EDGE));
      window.scrollBy(0, share * SPEED * (time - drag.time));
      update();
    }
    drag.time = time;
    drag.frame = requestAnimationFrame(scroll);
  }

  function end(apply) {
    if (!drag) {
      return;
    }
    const { item, from, to, frame } = drag;
    cancelAnimationFrame(frame);
    document.removeEventListener('keydown', onKey, true);
    clearMarks();
    item.style.translate = '';
    item.classList.remove('modn-priority__item--held');
    drag = null;
    if (apply && to !== from) {
      onMove(item, to);
    }
  }

  function onKey(event) {
    if (event.key === 'Escape') {
      event.preventDefault();
      event.stopPropagation();
      end(false);
    }
  }

  return {
    watch(handle, item) {
      handle.addEventListener('pointerdown', (event) => {
        if (drag || event.button !== 0 || !canMove()) {
          return;
        }
        event.preventDefault();
        handle.setPointerCapture(event.pointerId);
        const { top, height } = item.getBoundingClientRect();
        const from = [...list.children].indexOf(item);
        drag = {
          item,
          from,
          to: from,
          pointer: event.pointerId,
          y: event.clientY,
          grip: event.clientY - top - height / 2,
          shift: 0,
          time: performance.now(),
          frame: 0,
        };
        item.classList.add('modn-priority__item--held');
        document.addEventListener('keydown', onKey, true);
        drag.frame = requestAnimationFrame(scroll);
      });
      const own = (event) => drag?.item === item && drag.pointer === event.pointerId;
      handle.addEventListener('pointermove', (event) => {
        if (own(event)) {
          drag.y = event.clientY;
          update();
        }
      });
      handle.addEventListener('pointerup', (event) => own(event) && end(true));
      handle.addEventListener('lostpointercapture', (event) => own(event) && end(false));
    },
    cancel: () => end(false),
  };
}
