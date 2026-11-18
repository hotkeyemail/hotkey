import { Button } from "@hotkey/ui";
import { AddIcon as Plus } from "@hotkey/ui/icons";
import { useId, useState } from "react";
import { describeError } from "../../lib/error";
import { useAccountStatus, useConnectAccount, useDisconnectAccount } from "../../lib/mail";
import type { AccountStatus } from "../../lib/tauri/generated/bindings";
import { useUiPreferences } from "../ui-preferences";
import { MailChanges } from "./mail-changes";

export function AccountsSettings() {
  const { setOverlay } = useUiPreferences();
  const status = useAccountStatus();

  return (
    <div className="settings-group">
      <div className="group-heading">
        <h3>Your accounts</h3>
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
  const [showChanges, setShowChanges] = useState(false);
  const changesId = useId();
  const connect = useConnectAccount();
  const disconnect = useDisconnectAccount();
  const pending = connect.isPending || disconnect.isPending;
  const canReconnect = account.authentication !== "authenticated" || account.syncFailed;
  const error = connect.error ?? disconnect.error;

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
            Mail changes
          </Button>
          {canReconnect && (
            <Button
              variant="outline"
              size="sm"
              disabled={pending || account.authentication === "connecting"}
              onClick={() => {
                disconnect.reset();
                connect.mutate(account.id);
              }}
            >
              Reconnect
            </Button>
          )}
          {account.authentication === "authenticated" && (
            <Button
              variant="outline"
              size="sm"
              disabled={pending}
              onClick={() => {
                connect.reset();
                disconnect.mutate(account.id);
              }}
            >
              Disconnect
            </Button>
          )}
        </div>
      </div>
      {showChanges && <MailChanges accountId={account.id} id={changesId} />}
    </>
  );
}
