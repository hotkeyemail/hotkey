/** What decides whether one message of a thread has settled. */
export type MessageReadiness = {
  open: boolean;
  /** Its body has downloaded, so neither text nor attachments will arrive later. */
  bodyComplete: boolean;
  /** Its HTML is shown in a frame, which has to load and report a height. */
  needsFrame: boolean;
  frameReady: boolean;
  /** Its attachment list is known, so it cannot appear below the text later. */
  attachmentsKnown: boolean;
};

/**
 * Whether a thread can be shown without content arriving inside it or below it: its messages
 * are loaded, and every open message has its frame ready and its attachments known.
 */
export function isThreadReady(loaded: boolean, messages: readonly MessageReadiness[]): boolean {
  return (
    loaded &&
    messages.every(
      (message) =>
        !message.open || ((!message.needsFrame || message.frameReady) && message.attachmentsKnown),
    )
  );
}
