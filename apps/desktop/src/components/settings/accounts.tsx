import { Button } from "@hotkey/ui";
import { AddIcon as Plus, UsersIcon as Users } from "@hotkey/ui/icons";
import { useQuery } from "@tanstack/react-query";
import { getRouteApi } from "@tanstack/react-router";
import { useId, useState } from "react";
import { attentionCount, attentionQuery } from "../../lib/attention";
import { describeError } from "../../lib/error";
import { useAccountStatus, useConnectAccount } from "../../lib/mail";
import type { AccountStatus } from "../../lib/tauri/generated/bindings";
import { useUiPreferences } from "../ui-preferences";
import { MailChanges } from "./mail-changes";
import { type AccountAction, AccountActionDialog } from "./remove-account";

const Route = getRouteApi("/_app/settings");

export function AccountsSettings() {
  const { setOverlay } = useUiPreferences();
  const status = useAccountStatus();

  return (
    <div className="settings-group">
      <div className="group-heading">
        <h3>
          <Users size={14} aria-hidden="true" />
          Your accounts
        </h3>
        <Button variant="outline" size="sm" onClick={() => setOverlay("connect")}>
          <Plus />
          Add account
        </Button>
      </div>
      {status.isPending && <p role="status">Loading accounts…</p>}
      {status.isError && <p role="alert">{describeError(status.error)}</p>}
      {status.data?.accounts.length === 0 && <p>No accounts connected.</p>}
      {status.data?.accounts.map((account) => (
        <AccountCard key={account.id} account={account} />
      ))}
    </div>
  );
}

const authenticationLabel = {
  disconnected: "Disconnected",
  connecting: "Waiting for Google sign-in",
  authenticated: "Connected",
  reconnectRequired: "Reconnect required",
  credentialsUnavailable: "Credentials unavailable",
} satisfies Record<AccountStatus["authentication"], string>;

function accountStatusLabel(account: AccountStatus): string {
  if (account.authentication !== "authenticated") {
    return authenticationLabel[account.authentication];
  }
  if (account.syncFailed) {
    return "Sync stopped";
  }
  if (account.connection === "offline") {
    return "Gmail unavailable · retrying";
  }
  if (account.connection === "checking") {
    return "Checking Gmail connection";
  }
  return "Connected";
}

function AccountCard({ account }: { account: AccountStatus }) {
  const attention = useQuery(attentionQuery);
  const accountAttention = attention.data?.find((entry) => entry.accountId === account.id);
  // Stuck work is the reason the person usually arrives here from the indicator, so show it.
  const hasStuckWork = accountAttention !== undefined && attentionCount(accountAttention) > 0;
  const [showChangesChoice, setShowChanges] = useState<boolean | null>(null);
  const showChanges = showChangesChoice ?? hasStuckWork;
  const [pendingAction, setPendingAction] = useState<AccountAction | null>(null);
  const navigate = Route.useNavigate();
  const changesId = useId();
  const connect = useConnectAccount();
  const pending = connect.isPending;
  const canReconnect = account.authentication !== "authenticated" || account.syncFailed;
  const error = connect.error;

  function finishAction(completed: boolean) {
    const removed = completed && pendingAction === "remove";
    setPendingAction(null);
    if (removed) {
      // The address bar may still name the removed account.
      void navigate({ search: (previous) => ({ ...previous, account: undefined }) });
    }
  }

  return (
    <>
      <div className="account-card">
        <div className="account-card-details">
          <strong>{account.email}</strong>
          <small role="status">{accountStatusLabel(account)}</small>
          {account.remoteRevocationPending && (
            <small>Google has not confirmed access was revoked.</small>
          )}
          {error && <p role="alert">{describeError(error)}</p>}
        </div>
        <div className="account-card-actions">
          <Button
            variant="outline"
            size="sm"
            aria-expanded={showChanges}
            aria-controls={showChanges ? changesId : undefined}
            aria-label={`Mail changes for ${account.email}`}
            onClick={() => setShowChanges(!showChanges)}
          >
            {hasStuckWork && <span className="attention-dot" aria-hidden="true" />}
            Mail changes
          </Button>
          {canReconnect && (
            <Button
              variant="outline"
              size="sm"
              disabled={pending || account.authentication === "connecting"}
              onClick={() => connect.mutate(account.id)}
            >
              Reconnect
            </Button>
          )}
          {account.authentication === "authenticated" && (
            <Button
              variant="outline"
              size="sm"
              disabled={pending}
              onClick={() => setPendingAction("disconnect")}
            >
              Disconnect
            </Button>
          )}
          <Button
            variant="ghost"
            size="sm"
            disabled={pending || account.authentication === "connecting"}
            aria-label={`Remove ${account.email}`}
            onClick={() => setPendingAction("remove")}
          >
            Remove
          </Button>
        </div>
      </div>
      {showChanges && <MailChanges accountId={account.id} id={changesId} />}
      {pendingAction && (
        <AccountActionDialog account={account} action={pendingAction} onClose={finishAction} />
      )}
    </>
  );
}
