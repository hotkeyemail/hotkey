import { useQueryClient } from "@tanstack/react-query";
import { getRouteApi } from "@tanstack/react-router";
import {
  createContext,
  type ReactNode,
  useContext,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { resolveScope } from "../../lib/account-scope";
import {
  COMPOSER_UNSAVED_MESSAGE,
  type ComposerSnapshot,
  DraftSaver,
  EMPTY_DRAFT,
} from "../../lib/composer";
import {
  getDraft,
  observeQuitRequests,
  reloadDrafts,
  saveDraft,
  useDiscardDraft,
} from "../../lib/drafts";
import { describeError } from "../../lib/error";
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
import { appToasts } from "../../lib/toasts";
import { observeUpdateRestart } from "../../lib/updater";
import { readViewedAccount, resolveAccountId } from "../../lib/viewed-account";
import { useUiPreferences } from "../ui-preferences";

const appRoute = getRouteApi("/_app");

type ComposerState = {
  /** The message being written, or `null` when the composer has nothing open. */
  composer: ComposerSnapshot | null;
};

/** A message the composer can open: a new one, a reply, or a stored draft. */
type Start = { accountId: number; draftId: string | null; draft: Draft_Serialize };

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
  /** Opens a new message from the viewed account with these fields filled in. */
  startMessage: (fields: Partial<Draft_Serialize>) => Promise<string | null>;
  startReply: (accountId: number, messageId: number, mode: ReplyMode) => Promise<string | null>;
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
  /** Stores the latest text and resolves with the draft to send, or `null` if it was not stored. */
  prepareToSend: () => Promise<string | null>;
  /** Saves, then closes the composer. It stays open, showing why, if the save failed. */
  close: () => Promise<void>;
  /** Closes the composer and forgets the text, which could not be saved. */
  closeWithoutSaving: () => void;
  /** Throws the message away, including its stored draft. Resolves with a failure explanation. */
  discard: () => Promise<string | null>;
  /** The message was queued: forget its text and follow its delivery. */
  completeSend: (queued: OutgoingMessage) => void;
};

const ControlsContext = createContext<ComposerControls | null>(null);
const StateContext = createContext<ComposerState | null>(null);

/**
 * Holds the composer's editing buffer for the mail shell and keeps it saved.
 *
 * Rust owns the stored draft and everything that happens once a message is sent. The
 * buffer is what the person is typing: a `DraftSaver` saves it shortly after each edit
 * and reports honestly whether Rust has acknowledged it. Closing the composer saves
 * first, so closing never loses text.
 */
export function ComposerProvider({ children }: { children: ReactNode }) {
  const ui = useUiPreferences();
  const queryClient = useQueryClient();
  const { accounts } = useAccounts();
  const takeBackMessage = useTakeBack();
  const discardStoredDraft = useDiscardDraft();
  // A new message goes out from the account named in the address, else the one the sidebar is
  // filtered to, else the one viewed last, else the first. The composer's From field changes it.
  const accountScope = resolveScope(
    accounts.map((item) => item.id),
    ui.stored.values.lastViewedAccountId,
  );
  const namedAccountId = appRoute.useSearch().account;
  const viewedAccountId =
    resolveAccountId(
      accounts.map((account) => account.id),
      accounts.some((account) => account.id === namedAccountId)
        ? namedAccountId
        : accountScope.kind === "account"
          ? accountScope.accountId
          : undefined,
      readViewedAccount(queryClient),
    ) ?? null;
  const [composer, setComposer] = useState<ComposerSnapshot | null>(null);
  const sendToastRef = useRef<string | null>(null);

  // The saver is the buffer's owner; `composer` is what React renders of it.
  const saverRef = useRef<DraftSaver | null>(null);
  // The controls are created once; this keeps them reading the latest viewed account.
  const latestViewedAccount = useRef(viewedAccountId);
  latestViewedAccount.current = viewedAccountId;

  // Closing the window or quitting saves the text still waiting for its pause in typing.
  useEffect(
    () =>
      observeUpdateRestart(async () => {
        // The modal has stopped new input. Let already submitted edits settle before
        // acknowledging persistence; an uncertain/long-running edit blocks restart.
        const deadline = Date.now() + 10_000;
        while (queryClient.isMutating() > 0) {
          if (Date.now() >= deadline) {
            return false;
          }
          await new Promise((resolve) => setTimeout(resolve, 50));
        }
        return (await saverRef.current?.flush()) ?? true;
      }),
    [queryClient],
  );
  useEffect(() => observeQuitRequests(async () => (await saverRef.current?.flush()) ?? true), []);

  const { setOverlay } = ui;
  const { mutateAsync: takeBack } = takeBackMessage;
  const { mutateAsync: discardDraftById } = discardStoredDraft;
  const controls = useMemo<ComposerControls>(() => {
    function closeSendToast() {
      if (sendToastRef.current !== null) {
        appToasts.close(sendToastRef.current);
        sendToastRef.current = null;
      }
    }

    /** Opens `start`, replacing the message on screen; the replaced saver stops saving. */
    function install(start: Start) {
      const saver = new DraftSaver({
        accountId: start.accountId,
        draftId: start.draftId,
        draft: start.draft,
        save: async (draftId, draft, accountId) => {
          const savedId = await saveDraft(accountId, draftId, draft);
          // The list reports whether the provider has the draft; it changed with this save.
          void reloadDrafts(queryClient, accountId);
          return savedId;
        },
        discard: async (accountId, draftId) => {
          await discardDraftById({ accountId, draftId });
        },
        onChange: setComposer,
      });
      saverRef.current?.dispose();
      saverRef.current = saver;
      setComposer(saver.snapshot());
      setOverlay("compose");
    }

    function forget() {
      saverRef.current?.dispose();
      saverRef.current = null;
      setComposer(null);
      setOverlay(null);
    }

    /** Saves the message on screen. Resolves with an explanation if it could not be saved. */
    async function saveCurrent(): Promise<string | null> {
      const settled = (await saverRef.current?.flush()) ?? true;
      return settled ? null : COMPOSER_UNSAVED_MESSAGE;
    }

    /**
     * Replaces the message on screen with one `prepare` makes ready. The message being
     * replaced is saved first, and left alone if that fails.
     */
    async function startFrom(
      prepare: () => Promise<Start>,
      describeFailure: (error: unknown) => string,
    ): Promise<string | null> {
      const unsaved = await saveCurrent();
      if (unsaved !== null) {
        return unsaved;
      }
      let start: Start;
      try {
        start = await prepare();
      } catch (error) {
        return describeFailure(error);
      }
      // The person may have kept typing while Rust prepared the message.
      const unsavedNow = await saveCurrent();
      if (unsavedNow !== null) {
        return unsavedNow;
      }
      install(start);
      return null;
    }

    return {
      startNewMessage() {
        if (saverRef.current !== null) {
          setOverlay("compose");
          return;
        }
        const accountId = latestViewedAccount.current;
        if (accountId === null) {
          // Nothing can be sent without an account.
          setOverlay("connect");
          return;
        }
        install({ accountId, draftId: null, draft: EMPTY_DRAFT });
      },

      startMessage(fields) {
        const accountId = latestViewedAccount.current;
        if (accountId === null) {
          setOverlay("connect");
          return Promise.resolve(null);
        }
        return startFrom(
          async () => ({ accountId, draftId: null, draft: { ...EMPTY_DRAFT, ...fields } }),
          describeError,
        );
      },

      startReply(accountId, messageId, mode) {
        return startFrom(
          async () => ({
            accountId,
            draftId: null,
            draft: await draftReply(accountId, messageId, mode),
          }),
          describeOutgoingError,
        );
      },

      async openDraft(accountId, draftId) {
        const open = saverRef.current?.snapshot();
        if (open?.accountId === accountId && open.draftId === draftId) {
          setOverlay("compose");
          return null;
        }
        return startFrom(
          async () => ({ accountId, draftId, draft: await getDraft(accountId, draftId) }),
          describeError,
        );
      },

      takeBack(accountId, outgoingId, action) {
        return startFrom(async () => {
          const restored = await takeBack({ accountId, outgoingId, action });
          closeSendToast();
          // Rust put the message back among the drafts; the composer reopens that draft.
          return { accountId, draftId: restored.id, draft: restored.draft };
        }, describeOutgoingError);
      },

      edit(changes) {
        const saver = saverRef.current;
        if (saver) {
          saver.edit({ ...saver.snapshot().draft, ...changes });
        }
      },

      async changeSender(accountId) {
        const saver = saverRef.current;
        if (!saver) {
          return null;
        }
        if (saver.snapshot().draft.inReplyTo !== null) {
          return "A reply is sent from the account it answers.";
        }
        return saver.changeAccount(accountId);
      },

      async saveNow() {
        return (await saverRef.current?.flush()) ?? true;
      },

      async prepareToSend() {
        return (await saverRef.current?.ensureStored()) ?? null;
      },

      async close() {
        const unsaved = await saveCurrent();
        if (unsaved === null) {
          forget();
        }
      },

      closeWithoutSaving: forget,

      async discard() {
        const saver = saverRef.current;
        const draftId = (await saver?.settle()) ?? null;
        if (saver && draftId !== null) {
          try {
            await discardDraftById({ accountId: saver.snapshot().accountId, draftId });
          } catch (error) {
            return describeError(error);
          }
        }
        forget();
        return null;
      },

      completeSend(queued) {
        const accountId = saverRef.current?.snapshot().accountId;
        saverRef.current?.dispose();
        saverRef.current = null;
        setComposer(null);
        if (accountId !== undefined) {
          closeSendToast();
          sendToastRef.current = appToasts.add({
            id: `send-${accountId}-${queued.id}`,
            timeout: 0,
            data: { send: { accountId, queued } },
          });
        }
        setOverlay(null);
      },
    };
  }, [queryClient, setOverlay, takeBack, discardDraftById]);

  const state = useMemo(() => ({ composer }), [composer]);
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

/** The message being written. Re-renders on every edit; use sparingly. */
export function useComposerState(): ComposerState {
  const state = useContext(StateContext);
  if (!state) {
    throw new Error("Composer context is missing");
  }
  return state;
}
