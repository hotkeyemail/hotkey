import { createFileRoute, redirect } from "@tanstack/react-router";
import { useEffect } from "react";
import { AppShell } from "../components/app-shell";
import { ShortcutsProvider } from "../components/shortcuts/provider";
import { accountsQuery, sessionQuery } from "../lib/mail";
import { isOnboardingComplete } from "../lib/onboarding";
import { shortcutConfigQuery } from "../lib/shortcuts/storage";
import { enterAppWindow } from "../lib/window";

/** Pathless layout that owns the mail shell, its shared data and the account/starred search. */
export const Route = createFileRoute("/_app")({
  validateSearch: (search: Record<string, unknown>): { account?: number; starred?: boolean } => ({
    account:
      typeof search.account === "number" &&
      Number.isSafeInteger(search.account) &&
      search.account > 0
        ? search.account
        : undefined,
    starred: search.starred === true ? true : undefined,
  }),
  beforeLoad: () => {
    // First launch starts with setup; the mail shell is not reachable until it finishes.
    if (!isOnboardingComplete()) {
      throw redirect({ to: "/onboarding" });
    }
  },
  loader: async ({ context: { queryClient } }) => {
    // Prefetching never throws: a failed snapshot keeps the shell and settings
    // usable, and each consumer shows that snapshot's own error.
    await Promise.all([
      queryClient.prefetchQuery(accountsQuery),
      queryClient.prefetchQuery(sessionQuery),
      queryClient.prefetchQuery(shortcutConfigQuery),
    ]);
  },
  // Snapshots stay cached; route recovery (router.invalidate) reruns this loader,
  // which refetches only the snapshots that failed.
  staleTime: Number.POSITIVE_INFINITY,
  component: AppLayout,
});

function AppLayout() {
  // Idempotent: also covers reaching the app without going through setup.
  useEffect(() => {
    void enterAppWindow();
  }, []);
  return (
    <ShortcutsProvider>
      <AppShell />
    </ShortcutsProvider>
  );
}
