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
 * are loaded, and every open message has its body downloaded, its frame ready and its
 * attachments known.
 */
export function isThreadReady(loaded: boolean, messages: readonly MessageReadiness[]): boolean {
  return loaded && messages.every(isMessageReady);
}

function isMessageReady(message: MessageReadiness): boolean {
  if (!message.open) {
    return true;
  }
  const frameSettled = !message.needsFrame || message.frameReady;
  return message.bodyComplete && frameSettled && message.attachmentsKnown;
}
