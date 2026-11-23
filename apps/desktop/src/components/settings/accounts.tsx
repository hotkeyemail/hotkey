import { Button, Tooltip, TooltipContent, TooltipTrigger } from "@hotkey/ui";
import { ChevronRightIcon, GripIcon, UserAddIcon, UserUnfollowIcon } from "@hotkey/ui/icons";
import { useQuery } from "@tanstack/react-query";
import { getRouteApi } from "@tanstack/react-router";
import { useId, useState } from "react";
import { accountStatsQuery, useReorderAccounts } from "../../lib/account-profile";
import { describeAgo, describeCount, describeMoment } from "../../lib/account-profile/format";
import type { AccountStanding } from "../../lib/account-standing";
import { attentionCount, attentionQuery } from "../../lib/attention";
import { describeError } from "../../lib/error";
import { useAccountStatus, useAccounts, useConnectAccount } from "../../lib/mail";
import { accountCommandIds } from "../../lib/shortcuts/core";
import { type SortableHandleProps, useSortableList } from "../../lib/sortable";
import { describeElapsed, syncSnapshotQuery } from "../../lib/sync";
import type { Account, AccountStatus } from "../../lib/tauri/generated/bindings";
import { AccountMark } from "../account-mark";
import { AccountIdentityDialog } from "../accounts/identity-dialog";
import { useShortcuts } from "../shortcuts/provider";
import { useClock } from "../sidebar/use-clock";
import { useAccountStandings } from "../sidebar/use-standings";
import { useUiPreferences } from "../ui-preferences";
import { MailChanges } from "./mail-changes";
import { type AccountAction, AccountActionDialog } from "./remove-account";

const Route = getRouteApi("/_app/settings");

export function AccountsSettings() {
  const { setOverlay } = useUiPreferences();
  const status = useAccountStatus();
  const { accounts } = useAccounts();
  const standings = useAccountStandings(accounts);
  const reorder = useReorderAccounts();
  const sortable = useSortableList({
    ids: accounts.map((account) => account.id),
    label: (id) => accounts.find((account) => account.id === id)?.appearance.name ?? "Account",
    onReorder: (order) => reorder.mutate(order),
  });
  const ordered = sortable.order
    .map((id) => accounts.find((account) => account.id === id))
    .filter((account): account is Account => account !== undefined);

  return (
    <div className="settings-group">
      <div className="group-heading">
        <h3>Your accounts</h3>
        <Button variant="outline" size="sm" onClick={() => setOverlay("connect")}>
          <UserAddIcon />
          Add account
        </Button>
      </div>
      {status.isPending && <p role="status">Loading accounts…</p>}
      {status.isError && <p role="alert">{describeError(status.error)}</p>}
      {status.data?.accounts.length === 0 && <p>No accounts connected.</p>}
      {reorder.isError && <p role="alert">{describeError(reorder.error)}</p>}
      <ul className="account-list" ref={sortable.containerRef as React.RefObject<HTMLUListElement>}>
        {ordered.map((account, index) => {
          const accountStatus = status.data?.accounts.find((item) => item.id === account.id);
          return accountStatus ? (
            <li key={account.id} {...sortable.itemProps(account.id)} className="account-list-item">
              <AccountCard
                account={account}
                status={accountStatus}
                standing={standings.find((item) => item.accountId === account.id)}
                position={index}
                handle={sortable.handleProps(account.id)}
              />
            </li>
          ) : null;
        })}
      </ul>
      <p className="sr-only" role="status" aria-live="polite">
        {sortable.announcement}
      </p>
    </div>
  );
}

function StatusBadge({ standing, name }: { standing: AccountStanding | undefined; name: string }) {
  if (!standing) {
    return null;
  }
  return (
    <Tooltip>
      <TooltipTrigger
        render={
          <button
            type="button"
            className="status-badge"
            data-standing={standing.standing}
            aria-label={`${name}: ${standing.phrase}`}
          />
        }
      />
      <TooltipContent side="top">{standing.phrase}</TooltipContent>
    </Tooltip>
  );
}

type AccountCardProps = {
  account: Account;
  status: AccountStatus;
  standing: AccountStanding | undefined;
  /** Zero-based place in the person's order. */
  position: number;
  handle: SortableHandleProps;
};

function AccountCard({ account, status, standing, position, handle }: AccountCardProps) {
  const attention = useQuery(attentionQuery);
  const accountAttention = attention.data?.find((entry) => entry.accountId === account.id);
  // Stuck work is the reason the person usually arrives here from the indicator, so show it.
  const hasStuckWork = accountAttention !== undefined && attentionCount(accountAttention) > 0;
  const [openChoice, setOpen] = useState<boolean | null>(null);
  const open = openChoice ?? hasStuckWork;
  const [pendingAction, setPendingAction] = useState<AccountAction | null>(null);
  const [editing, setEditing] = useState(false);
  const navigate = Route.useNavigate();
  const detailsId = useId();
  const connect = useConnectAccount();
  const shortcuts = useShortcuts();
  const pending = connect.isPending;
  const connected = status.authentication === "authenticated";
  const needsReconnect = status.authentication === "reconnectRequired" || status.syncFailed;
  const connectLabel = needsReconnect ? "Reconnect" : connected ? "Disconnect" : "Connect";
  const name = account.appearance.name;
  const numberHint = accountCommandIds[position];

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
      <div className="account-card" data-open={open || undefined}>
        <div className="account-card-row">
          <button
            type="button"
            className="account-grip"
            aria-label={`Reorder ${name}`}
            title="Drag to reorder, or press Space and use the arrow keys"
            {...handle}
          >
            <GripIcon size={14} />
          </button>
          <button
            type="button"
            className="account-identity"
            aria-label={`Edit ${name}`}
            onClick={() => setEditing(true)}
          >
            <AccountMark
              appearance={account.appearance}
              providerLabel={account.providerLabel}
              size={18}
            />
            <span className="account-identity-text">
              <strong>{name}</strong>
              <small>{status.email}</small>
            </span>
          </button>
          {numberHint && (
            <kbd className="account-number" title="Shortcut to show this account">
              {shortcuts.label(numberHint)}
            </kbd>
          )}
          <StatusBadge standing={standing} name={name} />
          <div className="account-card-actions">
            <Button
              variant="outline"
              size="sm"
              disabled={pending || status.authentication === "connecting"}
              onClick={() => {
                if (connected && !needsReconnect) {
                  setPendingAction("disconnect");
                } else {
                  connect.mutate(account.id);
                }
              }}
            >
              {connectLabel}
            </Button>
            <Tooltip>
              <TooltipTrigger
                render={
                  <Button
                    variant="ghost"
                    size="icon-sm"
                    disabled={pending || status.authentication === "connecting"}
                    aria-label={`Remove ${name}`}
                    onClick={() => setPendingAction("remove")}
                  />
                }
              >
                <UserUnfollowIcon />
              </TooltipTrigger>
              <TooltipContent side="top">Remove account</TooltipContent>
            </Tooltip>
          </div>
          <button
            type="button"
            className="account-chevron"
            aria-expanded={open}
            aria-controls={detailsId}
            aria-label={`${open ? "Hide" : "Show"} details of ${name}`}
            onClick={() => setOpen(!open)}
          >
            {hasStuckWork && <span className="attention-dot" aria-hidden="true" />}
            <ChevronRightIcon size={14} />
          </button>
        </div>
        {connect.error && <p role="alert">{describeError(connect.error)}</p>}
        {status.remoteRevocationPending && (
          <p className="account-note">Google has not confirmed access was revoked.</p>
        )}
        <div className="account-details-collapse" data-open={open}>
          <div id={detailsId} className="account-details" inert={!open}>
            {open && <AccountDetails account={account} status={status} />}
            {open && <MailChanges accountId={account.id} id={`${detailsId}-changes`} />}
          </div>
        </div>
      </div>
      {editing && (
        <AccountIdentityDialog account={account} mode="edit" onClose={() => setEditing(false)} />
      )}
      {pendingAction && (
        <AccountActionDialog account={status} action={pendingAction} onClose={finishAction} />
      )}
    </>
  );
}

/** Facts about one account and what its stored mail adds up to. */
function AccountDetails({ account, status }: { account: Account; status: AccountStatus }) {
  const now = useClock();
  const stats = useQuery(accountStatsQuery(account.id));
  const snapshot = useQuery(syncSnapshotQuery(account.id));
  // Counts are of mail on this device: complete only once the whole history has arrived.
  const complete = snapshot.data?.coverage === "complete";
  return (
    <div className="account-facts">
      <dl>
        <div>
          <dt>Provider</dt>
          <dd>{account.providerLabel === "Gmail" ? "Google (Gmail)" : account.providerLabel}</dd>
        </div>
        {status.connectedAt && (
          <div>
            <dt>Connected</dt>
            <dd title={describeMoment(status.connectedAt)}>
              {describeAgo(status.connectedAt, now)}
            </dd>
          </div>
        )}
        <div>
          <dt>Last synced</dt>
          <dd>{status.lastSyncedAt ? describeElapsed(status.lastSyncedAt, now) : "Not yet"}</dd>
        </div>
      </dl>
      {stats.data && (
        <ul className="account-stats" aria-label="Mail on this device">
          <li>
            <strong>{describeCount(stats.data.received, complete)}</strong>
            <span>received</span>
          </li>
          <li>
            <strong>{describeCount(stats.data.sent, complete)}</strong>
            <span>sent</span>
          </li>
          <li>
            <strong>{describeCount(stats.data.spamCaught, complete)}</strong>
            <span>
              spam caught by {account.providerLabel === "Gmail" ? "Google" : "your provider"}
            </span>
          </li>
        </ul>
      )}
      {stats.isError && <p role="alert">{describeError(stats.error)}</p>}
    </div>
  );
}
