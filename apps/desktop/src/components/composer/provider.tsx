import { type QueryClient, useQueryClient } from "@tanstack/react-query";
import { getRouteApi, useLocation, useNavigate, useRouter } from "@tanstack/react-router";
import { type ReactNode, useEffect, useMemo, useRef, useState } from "react";
import { resolveScope, resolveViewAccount } from "../../lib/account-scope";
import {
  COMPOSER_UNSAVED_MESSAGE,
  type ComposerSnapshot,
  DraftSaver,
  EMPTY_DRAFT,
} from "../../lib/composer";
import { getDraft, observeQuitRequests, reloadDrafts, saveDraft } from "../../lib/drafts";
import { describeError } from "../../lib/error";
import { describeOutgoingError, draftReply } from "../../lib/outgoing";
import type { Draft_Serialize } from "../../lib/tauri/generated/bindings";
import { appToasts } from "../../lib/toasts";
import { observeUpdateRestart } from "../../lib/updater";
import { readViewedAccount } from "../../lib/viewed-account";
import { useAccounts } from "../accounts/hooks/use-accounts";
import { useDiscardDraft } from "../drafts/hooks/use-discard-draft";
import { useUiPreferences } from "../preferences/hooks/use-ui-preferences";
import {
  type ComposerControls,
  type ComposerReply,
  ControlsContext,
  StateContext,
} from "./context";
import { ComposerImageRead } from "./helpers/image-read";
import { viewSignature } from "./helpers/placement";
import { useTakeBack } from "./hooks/use-take-back";

const appRoute = getRouteApi("/_app");

declare module "@tanstack/history" {
  interface HistoryState {
    returnsOnClose?: boolean;
  }
}

/** A message the composer can open: a new one, a reply, or a stored draft. */
type Start = { accountId: number; draftId: string | null; draft: Draft_Serialize };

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
  const accountIds = accounts.map((account) => account.id);
  const accountScope = resolveScope(accountIds, ui.stored.values.lastViewedAccountId);
  const namedAccountId = appRoute.useSearch().account;
  const viewedAccountId =
    resolveViewAccount(
      accountIds,
      accountScope,
      namedAccountId !== undefined && accountIds.includes(namedAccountId)
        ? namedAccountId
        : undefined,
      readViewedAccount(queryClient),
    ) ?? null;
  const [composer, setComposer] = useState<ComposerSnapshot | null>(null);
  const [reply, setReply] = useState<ComposerReply | null>(null);
  const sendToastRef = useRef<string | null>(null);
  const navigate = useNavigate();
  const router = useRouter();
  const location = useLocation();
  const latestLocation = useRef(location);
  latestLocation.current = location;

  // The saver is the buffer's owner; `composer` is what React renders of it.
  const saverRef = useRef<DraftSaver | null>(null);
  const [imageRead] = useState(() => new ComposerImageRead());
  const flushDraft = useMemo(
    () => async () => {
      const saver = saverRef.current;
      const saved = await imageRead.flush(
        saver?.snapshot().key,
        async () => (await saver?.flush()) ?? true,
      );
      return saved && saverRef.current === saver;
    },
    [imageRead],
  );
  // The controls are created once; this keeps them reading the latest viewed account.
  const latestViewedAccount = useRef(viewedAccountId);
  latestViewedAccount.current = viewedAccountId;

  // Closing the window or quitting saves the text still waiting for its pause in typing.
  useEffect(
    () =>
      observeUpdateRestart(async () => {
        // The modal has stopped new input. Let already submitted edits settle before
        // acknowledging persistence; an uncertain/long-running edit blocks restart.
        if (!(await waitForMutations(queryClient))) {
          return false;
        }
        return flushDraft();
      }),
    [queryClient, flushDraft],
  );
  useEffect(() => observeQuitRequests(flushDraft), [flushDraft]);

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

    function showInDrafts(accountId: number, keepsReturn = false) {
      setOverlay(null);
      const { pathname, state } = latestLocation.current;
      const within = pathname === "/drafts";
      const returnsOnClose = within ? keepsReturn && state.returnsOnClose === true : true;
      void navigate({
        to: "/drafts",
        search: { account: accountId },
        replace: within,
        state: { returnsOnClose },
      });
    }

    function leaveDrafts() {
      const { pathname, state } = latestLocation.current;
      if (pathname === "/drafts" && state.returnsOnClose) {
        router.history.back();
      }
    }

    /**
     * Opens `start`, replacing the message on screen; the replaced saver stops saving.
     * A reply names the view it started from; anything else is written in Drafts.
     */
    function install(start: Start, reply: ComposerReply | null = null) {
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
      setReply(reply);
      if (reply === null) {
        showInDrafts(start.accountId, start.draftId === null);
      } else {
        setOverlay(null);
      }
    }

    function forget() {
      saverRef.current?.dispose();
      saverRef.current = null;
      setComposer(null);
      setReply(null);
    }

    /** Saves the message on screen. Resolves with an explanation if it could not be saved. */
    async function saveCurrent(): Promise<string | null> {
      const settled = await flushDraft();
      if (imageRead.pending(saverRef.current?.snapshot().key)) {
        return "Wait for the images to finish loading.";
      }
      return settled ? null : COMPOSER_UNSAVED_MESSAGE;
    }

    /**
     * Replaces the message on screen with one `prepare` makes ready. The message being
     * replaced is saved first, and left alone if that fails.
     */
    async function startFrom(
      prepare: () => Promise<Start>,
      describeFailure: (error: unknown) => string,
      reply: ComposerReply | null = null,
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
      install(start, reply);
      return null;
    }

    return {
      setImageReadPending(key, pending) {
        if (saverRef.current?.snapshot().key === key) {
          imageRead.set(key, pending);
        }
      },

      startNewMessage() {
        if (imageRead.pending(saverRef.current?.snapshot().key)) {
          return;
        }
        const accountId = latestViewedAccount.current;
        if (accountId === null) {
          // Nothing can be sent without an account.
          setOverlay("connect");
          return;
        }
        const blank = { accountId, draftId: null, draft: EMPTY_DRAFT };
        const open = saverRef.current;
        if (open === null) {
          install(blank);
          return;
        }
        void saveCurrent().then((unsaved) => {
          if (saverRef.current !== open || imageRead.pending(open.snapshot().key)) {
            return;
          }
          if (unsaved === null) {
            install(blank);
          } else {
            showInDrafts(open.snapshot().accountId, true);
          }
        });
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

      startReply(target, mode) {
        const { accountId, messageId } = target;
        const { current } = latestLocation;
        const reply = current.pathname === "/" ? { view: viewSignature(current), target } : null;
        return startFrom(
          async () => ({
            accountId,
            draftId: null,
            draft: await draftReply(accountId, messageId, mode),
          }),
          describeOutgoingError,
          reply,
        );
      },

      async openDraft(accountId, draftId) {
        const open = saverRef.current?.snapshot();
        if (open?.accountId === accountId && open.draftId === draftId) {
          showInDrafts(accountId);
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
        const saver = saverRef.current;
        const unsaved = await saveCurrent();
        if (unsaved === null && saverRef.current === saver) {
          forget();
          leaveDrafts();
        }
      },

      closeWithoutSaving() {
        forget();
        leaveDrafts();
      },

      async discard({ stay = false } = {}) {
        const saver = saverRef.current;
        const draftId = (await saver?.settle()) ?? null;
        if (saver && draftId !== null) {
          try {
            await discardDraftById({ accountId: saver.snapshot().accountId, draftId });
          } catch (error) {
            return describeError(error);
          }
        }
        if (saverRef.current === saver) {
          forget();
          if (!stay) {
            leaveDrafts();
          }
        }
        return null;
      },

      completeSend(queued, origin) {
        if (saverRef.current?.snapshot().key === origin.key) {
          forget();
          leaveDrafts();
        }
        closeSendToast();
        sendToastRef.current = appToasts.add({
          id: `send-${origin.accountId}-${queued.id}`,
          timeout: 0,
          data: { send: { accountId: origin.accountId, queued } },
        });
      },
    };
  }, [
    queryClient,
    navigate,
    router,
    setOverlay,
    takeBack,
    discardDraftById,
    imageRead,
    flushDraft,
  ]);

  const state = useMemo(() => ({ composer, reply }), [composer, reply]);
  return (
    <ControlsContext.Provider value={controls}>
      <StateContext.Provider value={state}>{children}</StateContext.Provider>
    </ControlsContext.Provider>
  );
}

function waitForMutations(queryClient: QueryClient): Promise<boolean> {
  if (queryClient.isMutating() === 0) {
    return Promise.resolve(true);
  }
  const deadline = AbortSignal.timeout(10_000);
  return new Promise((resolve) => {
    const timeout = () => finish(false);
    const unsubscribe = queryClient.getMutationCache().subscribe(() => {
      if (queryClient.isMutating() === 0) {
        finish(true);
      }
    });
    function finish(settled: boolean) {
      deadline.removeEventListener("abort", timeout);
      unsubscribe();
      resolve(settled);
    }
    deadline.addEventListener("abort", timeout);
  });
}
