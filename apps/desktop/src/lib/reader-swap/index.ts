/**
 * How the reader moves between conversations without showing one being built: the selection
 * settles, the next conversation is built out of sight behind the one on screen, and it
 * replaces that one when it is ready. Conversations ahead of the selection are built too, and
 * a selection that is not built yet is previewed from the list's own data.
 */
export { type Arrival, chosen, type StepDirection } from "./arrival";
export {
  advance,
  commitReady,
  heldConversations,
  noReader,
  previewing,
  type ReaderTarget,
  readerTarget,
  sameTargets,
} from "./layers";
export { neighbourhood } from "./neighbourhood";
export { isThreadReady, type MessageReadiness } from "./readiness";
export { NEIGHBOUR_SETTLE_MS, SETTLE_MS, SWAP_CAP_MS } from "./timing";
