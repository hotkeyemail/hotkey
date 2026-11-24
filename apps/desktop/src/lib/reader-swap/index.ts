/**
 * How the reader moves between conversations without showing one being built: the selection
 * settles, the next conversation is built out of sight behind the one on screen, and it
 * replaces that one when it is ready. Conversations around the selection are built ahead.
 */
export {
  ahead,
  around,
  commitIncoming,
  heldConversations,
  layersFor,
  neighboursToHold,
  noLayers,
  previewing,
  type ReaderLayers,
  type ReaderTarget,
  readerTarget,
  type StepDirection,
  selectionToShow,
} from "./layers";
export { isThreadReady, type MessageReadiness } from "./readiness";
export {
  NEIGHBOUR_AHEAD,
  NEIGHBOUR_RADIUS,
  NEIGHBOUR_SETTLE_MS,
  SETTLE_MS,
  SWAP_CAP_MS,
} from "./timing";
export { useReaderLayers } from "./use-reader-layers";
export { useSettled } from "./use-settled";
