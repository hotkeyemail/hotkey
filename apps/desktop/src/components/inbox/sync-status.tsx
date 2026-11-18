import { Button } from "@hotkey/ui";
import { RefreshCwIcon } from "@hotkey/ui/icons";
import { Link } from "@tanstack/react-router";
import { describeError } from "../../lib/error";
import { useAccountStatus, useReloadMail, useRequestMailSync } from "../../lib/mail";
import type { AccountStatus, Page } from "../../lib/tauri/generated/bindings";

const coverageLabels = {
  notStarted: "Preparing the first mail download",
  recentHeaders: "Downloading recent mail headers",
  history: "Downloading message bodies and older mail",
  complete: "Mail history downloaded",
} satisfies Record<Page["coverage"], string>;

function syncLabel(account: AccountStatus, coverage: Page["coverage"]): string {
  switch (account.authentication) {
    case "disconnected":
      return "Account disconnected";
    case "connecting":
      return "Waiting for Google sign-in";
    case "reconnectRequired":
      return "Reconnect Gmail to resume sync";
    case "credentialsUnavailable":
      return "Gmail credentials are unavailable";
    case "authenticated":
      if (account.syncFailed) {
        return "Mail sync stopped";
      }
      if (account.connection === "offline") {
        return "Gmail unavailable · waiting to retry";
      }
      return coverageLabels[coverage];
  }
}

export function InboxSyncStatus({
  accountId,
  coverage,
}: {
  accountId: number;
  coverage: Page["coverage"];
}) {
  const status = useAccountStatus();
  const account = status.data?.accounts.find((item) => item.id === accountId);
  const requestSync = useRequestMailSync();
  const reloadMail = useReloadMail();
  const needsAccountSettings =
    account !== undefined &&
    ((account.authentication !== "authenticated" && account.authentication !== "connecting") ||
      account.syncFailed);
  const label = account ? syncLabel(account, coverage) : coverageLabels[coverage];

  return (
    <div className="inbox-sync-status">
      <div className="inbox-sync-details">
        <p role="status">{requestSync.isPending ? "Requesting sync…" : label}</p>
        {requestSync.isError && <p role="alert">{describeError(requestSync.error)}</p>}
        {status.isError && <p role="alert">{describeError(status.error)}</p>}
      </div>
      {needsAccountSettings ? (
        <Link to="/settings" search={{ section: "accounts", account: accountId }}>
          Accounts
        </Link>
      ) : (
        <Button
          variant="ghost"
          size="sm"
          title="Request a sync for all connected accounts"
          disabled={requestSync.isPending || account?.authentication === "connecting"}
          onClick={() => {
            requestSync.mutate(undefined, { onSuccess: () => void reloadMail(accountId) });
          }}
        >
          <RefreshCwIcon size={14} />
          Sync now
        </Button>
      )}
    </div>
  );
}
