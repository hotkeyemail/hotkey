import {
  Button,
  Editable,
  EditableArea,
  EditableInput,
  EditablePreview,
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from "@hotkey/ui";
import { ChevronLeftIcon, GripIcon, UserAddIcon, UserUnfollowIcon } from "@hotkey/ui/icons";
import { useQuery } from "@tanstack/react-query";
import { getRouteApi } from "@tanstack/react-router";
import { useId, useState } from "react";
import {
  accountStatsQuery,
  isValidAccountName,
  MAX_ACCOUNT_NAME_CHARS,
  useReorderAccounts,
  useSetAccountAppearance,
} from "../../lib/account-profile";
import { describeAgo, describeCount, describeMoment } from "../../lib/account-profile/format";
import type { AccountStanding } from "../../lib/account-standing";
import { describeError } from "../../lib/error";
import { useAccountStatus, useAccounts, useConnectAccount } from "../../lib/mail";
import { type SortableHandleProps, useSortableList } from "../../lib/sortable";
import { syncSnapshotQuery } from "../../lib/sync";
import type { Account, AccountStatus } from "../../lib/tauri/generated/bindings";
import { AccountIconPicker } from "../accounts/icon-picker";
import { AccountStatusText } from "../accounts/status-text";
import { useClock } from "../sidebar/use-clock";
import { useAccountStandings } from "../sidebar/use-standings";
import { useUiPreferences } from "../ui-preferences";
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
        {ordered.map((account) => {
          const accountStatus = status.data?.accounts.find((item) => item.id === account.id);
          return accountStatus ? (
            <li key={account.id} {...sortable.itemProps(account.id)} className="account-list-item">
              <AccountCard
                account={account}
                status={accountStatus}
                standing={standings.find((item) => item.accountId === account.id)}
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

type AccountCardProps = {
  account: Account;
  status: AccountStatus;
  standing: AccountStanding | undefined;
  handle: SortableHandleProps;
};

function AccountCard({ account, status, standing, handle }: AccountCardProps) {
  const [detailsOpen, setDetailsOpen] = useState(false);
  const [pendingAction, setPendingAction] = useState<AccountAction | null>(null);
  const navigate = Route.useNavigate();
  const detailsId = useId();
  const connect = useConnectAccount();
  const save = useSetAccountAppearance();
  const pending = connect.isPending;
  const connected = status.authentication === "authenticated";
  const needsReconnect = status.authentication === "reconnectRequired" || status.syncFailed;
  const connectLabel = needsReconnect ? "Reconnect" : connected ? "Disconnect" : "Connect";
  const name = account.appearance.name;
  const [draft, setDraft] = useState(name);

  function finishAction(completed: boolean) {
    const removed = completed && pendingAction === "remove";
    setPendingAction(null);
    if (removed) {
      // The address bar may still name the removed account.
      void navigate({ search: (previous) => ({ ...previous, account: undefined }) });
    }
  }

  function commitName(next: string) {
    const trimmed = next.trim();
    if (trimmed === name || !isValidAccountName(trimmed)) {
      setDraft(name);
      return;
    }
    save.mutate(
      { accountId: account.id, appearance: { ...account.appearance, name: trimmed } },
      { onError: () => setDraft(name) },
    );
  }

  return (
    <>
      <div className="account-card" data-open={detailsOpen || undefined}>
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
          <AccountIconPicker
            appearance={account.appearance}
            providerLabel={account.providerLabel}
            label={`Change the icon of ${name}`}
            onChange={(change) =>
              save.mutate({
                accountId: account.id,
                appearance: { ...account.appearance, ...change },
              })
            }
          />
          <span className="account-identity-text">
            <Editable
              value={draft}
              activationMode="click"
              submitMode="both"
              maxLength={MAX_ACCOUNT_NAME_CHARS}
              onValueChange={({ value }) => setDraft(value)}
              onValueCommit={({ value }) => commitName(value)}
              onValueRevert={() => setDraft(name)}
              aria-label={`Name of ${name}`}
              className="account-name-editable"
            >
              <EditableArea className="account-name-area">
                <EditablePreview className="account-name-preview" />
                <EditableInput className="account-name-input" aria-label={`Name of ${name}`} />
              </EditableArea>
            </Editable>
            <small>{status.email}</small>
            <AccountStatusText standing={standing} />
          </span>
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
                    variant="destructive"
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
            aria-expanded={detailsOpen}
            aria-controls={detailsId}
            aria-label={`${detailsOpen ? "Hide" : "Show"} details of ${name}`}
            onClick={() => setDetailsOpen(!detailsOpen)}
          >
            <ChevronLeftIcon size={14} />
          </button>
        </div>
        {(connect.error || save.error) && (
          <p role="alert">{describeError(connect.error ?? save.error)}</p>
        )}
        {status.remoteRevocationPending && (
          <p className="account-note">Google has not confirmed access was revoked.</p>
        )}
        <div className="account-details-collapse" data-open={detailsOpen}>
          <div id={detailsId} className="account-details" inert={!detailsOpen}>
            {detailsOpen && <AccountDetails account={account} status={status} />}
          </div>
        </div>
      </div>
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
