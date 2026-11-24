/**
 * How long the selection must rest before the reader builds it. A held key repeats every 30 to
 * 90 ms, so it never gets here and builds nothing; a person stepping through the list does.
 */
export const SETTLE_MS = 120;

/**
 * The longest the reader keeps the previous conversation while the next one gets ready. It
 * covers the usual remote image, so the image does not push the page down once it is on screen,
 * and no more: a slow one arrives into the conversation after it is shown, because waiting for
 * it is a delay the person feels on every selection.
 */
export const SWAP_CAP_MS = 300;

/** How long the selection must rest before the conversations around it are built ahead. */
export const NEIGHBOUR_SETTLE_MS = 110;

/** How many conversations either side of the selection are built ahead when no direction is known. */
export const NEIGHBOUR_RADIUS = 2;

/** How many conversations are built ahead in the direction the selection is moving. */
export const NEIGHBOUR_AHEAD = 4;
