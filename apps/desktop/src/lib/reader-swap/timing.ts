/**
 * How long the selection must rest before the reader builds it. A held key repeats every 30 to
 * 90 ms, so it never gets here and builds nothing; a person stepping through the list does.
 */
export const SETTLE_MS = 120;

/**
 * The longest the reader keeps the previous conversation while the next one gets ready. It is
 * long enough for a remote image to arrive, because a swap before then lets the image push the
 * page down once it is on screen.
 */
export const SWAP_CAP_MS = 800;

/** How long the selection must rest before the conversations around it are built ahead. */
export const NEIGHBOUR_SETTLE_MS = 110;

/** How many conversations either side of the selection are built ahead. */
export const NEIGHBOUR_RADIUS = 2;
