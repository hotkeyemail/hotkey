import type { QueryClient } from "@tanstack/react-query";
import { createFileRoute, redirect, useNavigate } from "@tanstack/react-router";
import { useEffect } from "react";
import { ComposerProvider } from "../components/composer/provider";
import { OverlaysProvider } from "../components/dialogs/provider";
import { FolderWorkflowProvider } from "../components/folders/provider";
import { AppShell } from "../components/shell/app-shell";
import { ShortcutsProvider } from "../components/shortcuts/provider";
import { type UnifiedRole, unifiedFromParam } from "../lib/conversations";
import { notificationSearch, observeNotificationOpened } from "../lib/desktop-integration";
import { categoryFromParam, type FolderCategory, folderPathFromParam } from "../lib/folders";
import { accountsQuery, observeAccountStatus, observeMailSync } from "../lib/mail";
import { mailboxIdFromSearch } from "../lib/mailboxes";
import { isOnboardingComplete } from "../lib/onboarding";
import { shortcutConfigQuery } from "../lib/shortcuts";
import { invalidateSyncSnapshots } from "../lib/sync";
import { enterAppWindow } from "../lib/window";

/**
 * Whether the address names an account Hotkey does not have. The list is read again before
 * saying so, because the account may have been added since it was cached, and a list that a
 * removal has made out of date is not trusted either. A failed read does not count as missing.
 */
async function isAccountMissing(queryClient: QueryClient, accountId: number): Promise<boolean> {
  const names = (accounts: readonly { id: number }[] | undefined) =>
    accounts?.some((account) => account.id === accountId) === true;
  const cached = queryClient.getQueryState(accountsQuery.queryKey);
  if (cached && !cached.isInvalidated && names(cached.data)) {
    return false;
  }
  try {
    return !names(await queryClient.fetchQuery({ ...accountsQuery, staleTime: 0 }));
  } catch {
    return false;
  }
}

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
    unified: unifiedFromParam(search.unified),
    account:
      typeof search.account === "number" &&
      Number.isSafeInteger(search.account) &&
      search.account > 0
        ? search.account
        : undefined,
    mailbox: mailboxIdFromSearch(search.mailbox),
    folder: folderPathFromParam(search.folder),
    category: categoryFromParam(search.category),
  }),
  beforeLoad: async ({ context: { queryClient }, location, search }) => {
    if (!isOnboardingComplete()) {
      const accounts = await queryClient.fetchQuery(accountsQuery).catch(() => undefined);
      if (accounts?.length === 0) {
        throw redirect({ to: "/onboarding" });
      }
    }
    if (search.account !== undefined && (await isAccountMissing(queryClient, search.account))) {
      // The mailbox, folder and conversation belong to the missing account, so they go with it.
      throw redirect({
        to: location.pathname,
        replace: true,
        search: {
          ...location.search,
          account: undefined,
          mailbox: undefined,
          folder: undefined,
          thread: undefined,
        },
      });
    }
  },
  loader: async ({ context: { queryClient } }) => {
    await Promise.all([
      queryClient.prefetchQuery(accountsQuery),
      queryClient.prefetchQuery(shortcutConfigQuery),
    ]);
  },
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
  useEffect(() => {
    void enterAppWindow();
  }, []);
  return (
    <OverlaysProvider>
      <FolderWorkflowProvider>
        <ComposerProvider>
          <ShortcutsProvider>
            <AppShell />
          </ShortcutsProvider>
        </ComposerProvider>
      </FolderWorkflowProvider>
    </OverlaysProvider>
  );
}
