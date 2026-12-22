import { createContext } from "react";
import type { ComposerSnapshot } from "../../lib/composer";
import type { TakeBackAction } from "../../lib/outgoing";
import type { Draft_Serialize, ReplyMode } from "../../lib/tauri/generated/bindings";

export type ReplyTarget = {
  accountId: number;
  threadId: number;
  messageId: number;
  subject: string;
};

export type ComposerReply = { view: string; target: ReplyTarget };

/** What is being done to the message as a whole. Nothing else may change it meanwhile. */
export type ComposerOperation = "sending" | "discarding" | "changingSender";

export type ComposerState = {
  /** The message being written, or `null` when the composer has nothing open. */
  composer: ComposerSnapshot | null;
  /** The mail view a reply or forward started from, where it replaces the list. */
  reply: ComposerReply | null;
  operation: ComposerOperation | null;
  /** Why the last operation on this message failed; empty when none did. */
  failure: string;
  /** Images are still being read into the message. */
  imagesLoading: boolean;
};

export const NOTHING_OPEN: ComposerState = {
  composer: null,
  reply: null,
  operation: null,
  failure: "",
  imagesLoading: false,
};

export const IMAGES_LOADING_MESSAGE = "Wait for the images to finish loading.";
export const MESSAGE_HANDLED_MESSAGE = "This message is already being handled.";

/** Why the open message cannot be sent right now, or `undefined` when it can. */
export function whySendWaits({ imagesLoading, operation }: ComposerState): string | undefined {
  if (imagesLoading) {
    return IMAGES_LOADING_MESSAGE;
  }
  return operation === null ? undefined : MESSAGE_HANDLED_MESSAGE;
}

/**
 * Where a stored draft stands with the composer: it is the open message, or a message being
 * sent, discarded or moved that may no longer be open, or the composer does not hold it.
 */
export type DraftStanding = "open" | "handled" | "stored";

/**
 * Operations that start, change or finish a message. They are stable between renders so
 * the inbox and settings do not re-render on every keystroke in the composer.
 *
 * The starting operations resolve with a safe explanation when they could not start, or
 * `null` when the composer is now open or a later request to open, close, discard or send a
 * message took their place.
 */
export type ComposerControls = {
  setImageReadPending: (key: number, pending: boolean) => void;
  /** Opens the composer on the message being written, or a blank one for the viewed account. */
  startNewMessage: () => void;
  /** Opens a new message from the viewed account with these fields filled in. */
  startMessage: (fields: Partial<Draft_Serialize>) => Promise<string | null>;
  startReply: (target: ReplyTarget, mode: ReplyMode) => Promise<string | null>;
  /** Where a stored draft stands now, also when it changed since the last render. */
  draftStanding: (accountId: number, draftId: string) => DraftStanding;
  /** Opens a stored draft in the composer. */
  openDraft: (accountId: number, draftId: string) => Promise<string | null>;
  /** Takes a message back from the outgoing queue and opens its restored draft. */
  takeBack: (
    accountId: number,
    outgoingId: string,
    action: TakeBackAction,
  ) => Promise<string | null>;
  edit: (changes: Partial<Draft_Serialize>) => void;
  /**
   * Chooses the account that sends the message, moving its stored draft there. Resolves
   * with a safe explanation when it could not, `null` when the account was changed.
   */
  changeSender: (accountId: number) => Promise<string | null>;
  /** Saves any pending edit now. Resolves `true` once nothing is left unsaved. */
  saveNow: () => Promise<boolean>;
  /** Stores the latest text and resolves with its draft, or `null` if it was not stored. */
  ensureStored: () => Promise<string | null>;
  /**
   * Stores the latest text, queues it and hands it over, closing the message if it is still
   * open. Ignored while the message has to wait; a failure is published with the message.
   */
  send: () => Promise<void>;
  /** Saves, then closes the composer. It stays open, showing why, if the save failed. */
  close: () => Promise<void>;
  /** Closes the composer and forgets the text, which could not be saved. */
  closeWithoutSaving: () => void;
  /** Throws the message away, including its stored draft. Resolves with a failure explanation. */
  discard: (options?: { stay?: boolean }) => Promise<string | null>;
};

export const ControlsContext = createContext<ComposerControls | null>(null);
export const StateContext = createContext<ComposerState | null>(null);
