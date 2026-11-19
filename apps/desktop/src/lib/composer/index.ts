import type { Draft_Serialize } from "../tauri/generated/bindings";

/**
 * The composer's editing buffer.
 *
 * Rust owns what happens to a message once it is sent. Until then the text lives only
 * here, so it is unacknowledged: it is lost if the app quits (durable drafts are a
 * separate milestone). Nothing in this module talks to Rust.
 */
export type ComposerBuffer = {
  /** The account the message is written for and will be sent from. */
  accountId: number;
  draft: Draft_Serialize;
  /**
   * What the buffer started as when Rust can produce it again (a reply's recipients and
   * subject). A buffer still equal to its baseline holds nothing worth protecting.
   */
  baseline: Draft_Serialize;
};

export const EMPTY_DRAFT: Draft_Serialize = {
  to: "",
  cc: "",
  bcc: "",
  subject: "",
  body: "",
  inReplyTo: null,
};

/** Shown instead of starting something that would overwrite the message being written. */
export const COMPOSER_BUSY_MESSAGE =
  "Finish or discard the message you are writing first. Nothing was changed.";

/** A blank message for `accountId`. */
export function newMessageBuffer(accountId: number): ComposerBuffer {
  return { accountId, draft: EMPTY_DRAFT, baseline: EMPTY_DRAFT };
}

/** A reply or forward Rust prefilled. Rust can prefill it again, so it is disposable until edited. */
export function bufferFromReply(accountId: number, draft: Draft_Serialize): ComposerBuffer {
  return { accountId, draft, baseline: draft };
}

/**
 * A message the person already wrote and took back (undo send, discard from the outbox).
 * It is never disposable: Rust no longer holds it.
 */
export function bufferFromTakenBackDraft(
  accountId: number,
  draft: Draft_Serialize,
): ComposerBuffer {
  return { accountId, draft, baseline: EMPTY_DRAFT };
}

export function sameDraft(first: Draft_Serialize, second: Draft_Serialize): boolean {
  return (
    first.to === second.to &&
    first.cc === second.cc &&
    first.bcc === second.bcc &&
    first.subject === second.subject &&
    first.body === second.body &&
    first.inReplyTo === second.inReplyTo
  );
}

/** Whether starting another message may replace this buffer without losing anyone's work. */
export function isDisposable(buffer: ComposerBuffer | null): boolean {
  return buffer === null || sameDraft(buffer.draft, buffer.baseline);
}
