import { getRouteApi } from "@tanstack/react-router";
import { createContext, type ReactNode, useContext, useMemo, useRef, useState } from "react";
import {
  bufferFromReply,
  bufferFromTakenBackDraft,
  COMPOSER_BUSY_MESSAGE,
  type ComposerBuffer,
  isDisposable,
  newMessageBuffer,
} from "../../lib/composer";
import { useAccounts } from "../../lib/mail";
import {
  describeOutgoingError,
  draftReply,
  type TakeBackAction,
  useTakeBack,
} from "../../lib/outgoing";
import type {
  Draft_Serialize,
  OutgoingMessage,
  ReplyMode,
} from "../../lib/tauri/generated/bindings";
import { useUiPreferences } from "../ui-preferences";

const appRoute = getRouteApi("/_app");

/** A message just queued, followed by the send status until the person is done with it. */
type TrackedMessage = { accountId: number; queued: OutgoingMessage };

type ComposerState = {
  buffer: ComposerBuffer | null;
  tracked: TrackedMessage | null;
};

/**
 * Operations that start, change or finish a message. They are stable between renders so
 * the inbox and settings do not re-render on every keystroke in the composer.
 *
 * The starting operations resolve with a safe explanation when they could not start,
 * or `null` when the composer is now open.
 */
type ComposerControls = {
  /** Opens the composer on the message being written, or a blank one for the viewed account. */
  startNewMessage: () => void;
  startReply: (accountId: number, messageId: number, mode: ReplyMode) => Promise<string | null>;
  /** Gives a message back from the outgoing queue and opens it in the composer. */
  takeBack: (
    accountId: number,
    outgoingId: string,
    action: TakeBackAction,
  ) => Promise<string | null>;
  edit: (changes: Partial<Draft_Serialize>) => void;
  /** Throws away the message being written. */
  discard: () => void;
  /** The message was queued: forget its text and follow its delivery. */
  completeSend: (accountId: number, queued: OutgoingMessage) => void;
  stopTracking: () => void;
};

const ControlsContext = createContext<ComposerControls | null>(null);
const StateContext = createContext<ComposerState | null>(null);

/**
 * Holds the composer's unacknowledged editing buffer for the mail shell.
 *
 * Rust owns every outcome of sending; the buffer is only what the person is typing. It
 * survives closing the dialog, so Escape never loses text, but not quitting the app.
 */
export function ComposerProvider({ children }: { children: ReactNode }) {
  const ui = useUiPreferences();
  const { accounts } = useAccounts();
  const takeBackMessage = useTakeBack();
  const viewedAccountId = appRoute.useSearch().account ?? accounts[0]?.id ?? null;
  const [state, setState] = useState<ComposerState>({ buffer: null, tracked: null });

  // The controls are created once; these keep them reading the latest values.
  const latestState = useRef(state);
  latestState.current = state;
  const latestViewedAccount = useRef(viewedAccountId);
  latestViewedAccount.current = viewedAccountId;

  const { setOverlay } = ui;
  const { mutateAsync: takeBack } = takeBackMessage;
  const controls = useMemo<ComposerControls>(() => {
    function replaceBuffer(buffer: ComposerBuffer) {
      setState((current) => ({ ...current, buffer }));
      setOverlay("compose");
    }

    return {
      startNewMessage() {
        const { buffer } = latestState.current;
        if (buffer !== null && !isDisposable(buffer)) {
          setOverlay("compose");
          return;
        }
        const accountId = latestViewedAccount.current;
        if (accountId === null) {
          // Nothing can be sent without an account.
          setOverlay("connect");
          return;
        }
        replaceBuffer(newMessageBuffer(accountId));
      },

      async startReply(accountId, messageId, mode) {
        if (!isDisposable(latestState.current.buffer)) {
          return COMPOSER_BUSY_MESSAGE;
        }
        try {
          const draft = await draftReply(accountId, messageId, mode);
          // The person may have started writing while Rust prepared the draft.
          if (!isDisposable(latestState.current.buffer)) {
            return COMPOSER_BUSY_MESSAGE;
          }
          replaceBuffer(bufferFromReply(accountId, draft));
          return null;
        } catch (error) {
          return describeOutgoingError(error);
        }
      },

      async takeBack(accountId, outgoingId, action) {
        // Check before asking Rust: once it has given the message back, only this buffer
        // holds the text, so the buffer must be free to receive it.
        if (!isDisposable(latestState.current.buffer)) {
          return COMPOSER_BUSY_MESSAGE;
        }
        try {
          const draft = await takeBack({ accountId, outgoingId, action });
          setState((current) => ({ ...current, tracked: null }));
          replaceBuffer(bufferFromTakenBackDraft(accountId, draft));
          return null;
        } catch (error) {
          return describeOutgoingError(error);
        }
      },

      edit(changes) {
        setState((current) => {
          if (current.buffer === null) {
            return current;
          }
          const draft = { ...current.buffer.draft, ...changes };
          return { ...current, buffer: { ...current.buffer, draft } };
        });
      },

      discard() {
        setState((current) => ({ ...current, buffer: null }));
        setOverlay(null);
      },

      completeSend(accountId, queued) {
        setState({ buffer: null, tracked: { accountId, queued } });
        setOverlay(null);
      },

      stopTracking() {
        setState((current) => ({ ...current, tracked: null }));
      },
    };
  }, [setOverlay, takeBack]);

  return (
    <ControlsContext.Provider value={controls}>
      <StateContext.Provider value={state}>{children}</StateContext.Provider>
    </ControlsContext.Provider>
  );
}

export function useComposerControls(): ComposerControls {
  const controls = useContext(ControlsContext);
  if (!controls) {
    throw new Error("Composer context is missing");
  }
  return controls;
}

/** The buffer and the message being followed. Re-renders on every edit; use sparingly. */
export function useComposerState(): ComposerState {
  const state = useContext(StateContext);
  if (!state) {
    throw new Error("Composer context is missing");
  }
  return state;
}
