export const MIN_LIST_WIDTH = 280;
export const DEFAULT_LIST_WIDTH = 330;
export const MAX_LIST_WIDTH = 640;
/** Room the reader keeps, so the list can never push it out of the window. */
const MIN_READER_WIDTH = 360;

/** Keeps the list inside `available`, the width of the workspace that holds list and reader. */
export function clampListWidth(width: number, available: number) {
  const max = Math.max(MIN_LIST_WIDTH, Math.min(MAX_LIST_WIDTH, available - MIN_READER_WIDTH));
  return Math.max(MIN_LIST_WIDTH, Math.min(width, max));
}
