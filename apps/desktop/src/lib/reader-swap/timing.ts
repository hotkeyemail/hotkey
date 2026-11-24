/**
 * How long a stepped-to selection must rest before the reader builds it. A held key moves at
 * most every [`REPEAT_INTERVAL_MS`], and a skipped repeat doubles that gap, so this is longer
 * than two intervals: it never gets here during a hold and builds nothing, while a person
 * stepping through the list does.
 */
export const SETTLE_MS = 160;

/**
 * The longest the reader keeps the previous conversation while the next one gets ready. It
 * covers the usual remote image, so the image does not push the page down once it is on screen,
 * and no more: a slow one arrives into the conversation after it is shown, because waiting for
 * it is a delay the person feels on every selection.
 */
export const SWAP_CAP_MS = 300;

/** How long the selection must rest before the conversations around it are built ahead. */
export const NEIGHBOUR_SETTLE_MS = 160;

/** How many conversations either side of the selection are built ahead when no direction is known. */
export const NEIGHBOUR_RADIUS = 2;

/** How many conversations are built ahead in the direction the selection is moving. */
export const NEIGHBOUR_AHEAD = 4;
