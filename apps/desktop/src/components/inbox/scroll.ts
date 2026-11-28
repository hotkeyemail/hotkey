// Space kept between the selected row and the list edge, so scrolling starts before the
// selection touches the border.
const EDGE_PADDING_PX = 38;

// Browser smooth scrolling takes several hundred milliseconds, which feels floaty when J/K is
// held. A short ease-out keeps single steps soft without trailing behind a held key.
const SCROLL_DURATION_MS = 500;

// A held key can press faster than the animation finishes, so the list would fall further
// behind with every press until the selected row left the screen. When a press retargets a
// running animation, the list is first moved to within this distance of the new target. It is
// below the edge padding so the selected row always stays visible.
const MAX_LAG_PX = EDGE_PADDING_PX / 2;

let activeFrame: number | null = null;

function cancelActiveScroll(): void {
  if (activeFrame !== null) {
    cancelAnimationFrame(activeFrame);
    activeFrame = null;
  }
}

function easeOutCubic(progress: number): number {
  return 1 - (1 - progress) ** 3;
}

/**
 * Returns the scroll position that brings the row inside the padded viewport, or null when it
 * is already comfortably visible. Positions are absolute, so the result stays correct while a
 * previous animation is still in flight.
 */
function targetScrollTop(list: HTMLElement, row: HTMLElement): number | null {
  const listRect = list.getBoundingClientRect();
  const rowRect = row.getBoundingClientRect();
  const rowTop = rowRect.top - listRect.top + list.scrollTop;
  const rowBottom = rowTop + rowRect.height;

  const visibleTop = list.scrollTop + EDGE_PADDING_PX;
  const visibleBottom = list.scrollTop + list.clientHeight - EDGE_PADDING_PX;

  if (rowTop < visibleTop) {
    return rowTop - EDGE_PADDING_PX;
  }
  if (rowBottom > visibleBottom) {
    return rowBottom - list.clientHeight + EDGE_PADDING_PX;
  }
  return null;
}

export function scrollRowIntoView(list: HTMLElement, row: HTMLElement, animate: boolean): void {
  const isRetargeting = activeFrame !== null;
  cancelActiveScroll();

  const target = targetScrollTop(list, row);
  if (target === null) {
    return;
  }

  if (!animate) {
    list.scrollTop = target;
    return;
  }

  if (isRetargeting) {
    list.scrollTop = Math.min(Math.max(list.scrollTop, target - MAX_LAG_PX), target + MAX_LAG_PX);
  }
  const startTop = list.scrollTop;
  const startTime = performance.now();
  const step = (now: number) => {
    const progress = Math.min(1, (now - startTime) / SCROLL_DURATION_MS);
    list.scrollTop = startTop + (target - startTop) * easeOutCubic(progress);
    activeFrame = progress < 1 ? requestAnimationFrame(step) : null;
  };
  activeFrame = requestAnimationFrame(step);
}
