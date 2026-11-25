import { createFileRoute, redirect, useNavigate } from "@tanstack/react-router";
import { useEffect } from "react";
import { ComposerProvider } from "../components/composer/provider";
import { AppShell } from "../components/shell/app-shell";
import { ShortcutsProvider } from "../components/shortcuts/provider";
import { type UnifiedRole, unifiedFromParam } from "../lib/conversations";
import { notificationSearch, observeNotificationOpened } from "../lib/desktop-integration";
import { categoryFromParam, type FolderCategory, folderPathFromParam } from "../lib/folders";
import { accountsQuery, observeAccountStatus, observeMailSync } from "../lib/mail";
import { mailboxIdFromSearch } from "../lib/mailboxes";
import { isOnboardingComplete } from "../lib/onboarding";
import { shortcutConfigQuery } from "../lib/shortcuts/storage";
import { invalidateSyncSnapshots } from "../lib/sync";
import { enterAppWindow } from "../lib/window";

/** Pathless layout that owns the mail shell, its shared data and the account/mailbox search. */
export const Route = createFileRoute("/_app")({
  validateSearch: (
    search: Record<string, unknown>,
  ): {
    account?: number;
    mailbox?: number;
    folder?: string;
    category?: FolderCategory;
    unified?: UnifiedRole;
  } => ({
    // One role of every account together, the Inbox by default. A mailbox named beside it wins,
    // and an account named beside it only anchors the view.
    unified: unifiedFromParam(search.unified),
    account:
      typeof search.account === "number" &&
      Number.isSafeInteger(search.account) &&
      search.account > 0
        ? search.account
        : undefined,
    // A mailbox belongs to one account; Rust rejects an ID the account does not have.
    mailbox: mailboxIdFromSearch(search.mailbox),
    // A folder with no label of its own, named by path: the labels below it make it up. It
    // belongs to one account, like a mailbox, and a mailbox named beside it wins.
    folder: folderPathFromParam(search.folder),
    // One inbox category of every account that has it. Named beside a mailbox or folder, those win.
    category: categoryFromParam(search.category),
  }),
  beforeLoad: async ({ context: { queryClient } }) => {
    if (isOnboardingComplete()) {
      return;
    }
    // A saved account admits the user even when offline or disconnected.
    // An unreadable account list belongs in the app's error recovery.
    const accounts = await queryClient.fetchQuery(accountsQuery).catch(() => undefined);
    if (accounts?.length === 0) {
      throw redirect({ to: "/onboarding" });
    }
  },
  loader: async ({ context: { queryClient } }) => {
    // Prefetching never throws: a failed snapshot keeps the shell and settings
    // usable, and each consumer shows that snapshot's own error.
    await Promise.all([
      queryClient.prefetchQuery(accountsQuery),
      queryClient.prefetchQuery(shortcutConfigQuery),
    ]);
  },
  // Snapshots stay cached; route recovery (router.invalidate) reruns this loader,
  // which refetches only the snapshots that failed.
  staleTime: Number.POSITIVE_INFINITY,
  component: AppLayout,
});

function AppLayout() {
  const { queryClient } = Route.useRouteContext();
  const navigate = useNavigate();
  useEffect(
    () =>
      observeNotificationOpened((target) => {
        void navigate({ to: "/", search: notificationSearch(target) });
      }),
    [navigate],
  );
  useEffect(() => observeMailSync(queryClient), [queryClient]);
  useEffect(
    () => observeAccountStatus(queryClient, () => void invalidateSyncSnapshots(queryClient)),
    [queryClient],
  );
  // Idempotent: also covers reaching the app without going through setup.
  useEffect(() => {
    void enterAppWindow();
  }, []);
  return (
    <ComposerProvider>
      <ShortcutsProvider>
        <AppShell />
      </ShortcutsProvider>
    </ComposerProvider>
  );
}
