import { type QueryClient, useQueryClient } from "@tanstack/react-query";
import { useLocation, useNavigate, useRouter } from "@tanstack/react-router";
import { type ReactNode, useEffect, useRef, useState } from "react";
import { getDraft, observeQuitRequests, reloadDrafts, saveDraft } from "../../lib/drafts";
import { draftReply } from "../../lib/outgoing";
import { appToasts } from "../../lib/toasts";
import { observeUpdateRestart } from "../../lib/updater";
import { useViewedAccount } from "../accounts/hooks/use-viewed-account";
import { useDiscardDraft } from "../drafts/hooks/use-discard-draft";
import { useUiPreferences } from "../preferences/hooks/use-ui-preferences";
import { type ComposerState, ControlsContext, StateContext } from "./context";
import { viewSignature } from "./helpers/placement";
import { useTakeBack } from "./hooks/use-take-back";
import { createComposerSession } from "./session";

declare module "@tanstack/history" {
  interface HistoryState {
    returnsOnClose?: boolean;
  }
}

export function ComposerProvider({ children }: { children: ReactNode }) {
  const ui = useUiPreferences();
  const queryClient = useQueryClient();
  const takeBackMessage = useTakeBack();
  const discardStoredDraft = useDiscardDraft();
  const viewedAccountId = useViewedAccount().accountId ?? null;

  const [state, publish] = useState<ComposerState>({ composer: null, reply: null });
  const navigate = useNavigate();
  const router = useRouter();
  const location = useLocation();
  const adapters = {
    location,
    navigate,
    router,
    viewedAccountId,
    setOverlay: ui.setOverlay,
    takeBack: takeBackMessage.mutateAsync,
    discard: discardStoredDraft.mutateAsync,
  };
  const latest = useRef(adapters);
  latest.current = adapters;
  const [controls] = useState(() => {
    let sendToast: string | null = null;
    function closeSendToast() {
      if (sendToast !== null) {
        appToasts.close(sendToast);
        sendToast = null;
      }
    }

    function showInDrafts(accountId: number, keepsReturn = false) {
      latest.current.setOverlay(null);
      const { pathname, state } = latest.current.location;
      const within = pathname === "/drafts";
      const returnsOnClose = within ? keepsReturn && state.returnsOnClose === true : true;
      void latest.current.navigate({
        to: "/drafts",
        search: { account: accountId },
        replace: within,
        state: { returnsOnClose },
      });
    }

    function leaveDrafts() {
      const { pathname, state } = latest.current.location;
      if (pathname === "/drafts" && state.returnsOnClose) {
        latest.current.router.history.back();
      }
    }

    return createComposerSession({
      publish,
      showInDrafts,
      leaveDrafts,
      getDraft,
      draftReply,
      account: () => latest.current.viewedAccountId,
      connect: () => latest.current.setOverlay("connect"),
      showReply: () => latest.current.setOverlay(null),
      replyView: () => {
        const { location } = latest.current;
        return location.pathname === "/" ? viewSignature(location) : null;
      },
      save: async (draftId, draft, accountId) => {
        const savedId = await saveDraft(accountId, draftId, draft);
        void reloadDrafts(queryClient, accountId);
        return savedId;
      },
      discard: async (accountId, draftId) => {
        await latest.current.discard({ accountId, draftId });
      },

      async takeBack(request) {
        const restored = await latest.current.takeBack(request);
        closeSendToast();
        return restored;
      },
      notifySend(queued, origin) {
        closeSendToast();
        sendToast = appToasts.add({
          id: `send-${origin.accountId}-${queued.id}`,
          timeout: 0,
          data: { send: { accountId: origin.accountId, queued } },
        });
      },
    });
  });
  const flushDraft = controls.flush;
  useEffect(
    () =>
      observeUpdateRestart(async () => {
        if (!(await waitForMutations(queryClient))) {
          return false;
        }
        return flushDraft();
      }),
    [queryClient, flushDraft],
  );
  useEffect(() => observeQuitRequests(flushDraft), [flushDraft]);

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
