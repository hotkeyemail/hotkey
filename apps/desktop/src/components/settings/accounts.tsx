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
import { GripIcon, TrashIcon, UserAddIcon, UsersIcon as Users } from "@hotkey/ui/icons";
import { getRouteApi } from "@tanstack/react-router";
import { useState } from "react";
import {
  accountNameProblem,
  isValidAccountName,
  MAX_ACCOUNT_NAME_CHARS,
} from "../../lib/account-profile";
import type { AccountStanding } from "../../lib/account-standing";
import { describeError } from "../../lib/error";
import type { Account, AccountStatus } from "../../lib/tauri/generated/bindings";
import { useAccountStatus } from "../accounts/hooks/use-account-status";
import { useAccounts } from "../accounts/hooks/use-accounts";
import { useConnectAccount } from "../accounts/hooks/use-connect-account";
import { useSetAccountAppearance } from "../accounts/hooks/use-set-account-appearance";
import { AccountStatusText } from "../accounts/status-text";
import { useUiPreferences } from "../preferences/hooks/use-ui-preferences";
import { AccountMark } from "../shell/account-mark";
import { useAccountStandings } from "../sidebar/hooks/use-standings";
import type { SortableHandleProps } from "./helpers/sortable";
import { useReorderAccounts } from "./hooks/use-reorder-accounts";
import { useSortableList } from "./hooks/use-sortable-list";
import { type AccountAction, AccountActionDialog } from "./remove-account";

const Route = getRouteApi("/_app/settings");

export function AccountsSettings() {
  const { setOverlay } = useUiPreferences();
  const status = useAccountStatus();
  const { accounts, error: accountsError } = useAccounts();
  const standings = useAccountStandings(accounts);
  const reorder = useReorderAccounts();
  const sortable = useSortableList({
    ids: accounts.map((account) => account.id),
    label: (id) => accounts.find((account) => account.id === id)?.appearance.name ?? "Account",
    onReorder: (order) => reorder.mutate(order),
    // Reorders never overlap, so a refused one cannot restore an order that was never stored.
    disabled: reorder.isPending,
  });
  const ordered = sortable.order
    .map((id) => accounts.find((account) => account.id === id))
    .filter((account): account is Account => account !== undefined);

  return (
    <div className="settings-group">
      <div className="group-heading">
        <h3>
          <Users size={14} aria-hidden="true" />
          Your accounts
        </h3>
        <Button variant="outline" size="sm" onClick={() => setOverlay("connect")}>
          <UserAddIcon />
          Add account
        </Button>
      </div>
      {status.isPending && <p role="status">Loading accounts…</p>}
      {status.isError && <p role="alert">{describeError(status.error)}</p>}
      {accountsError && <p role="alert">{accountsError}</p>}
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
  const [pendingAction, setPendingAction] = useState<AccountAction | null>(null);
  const navigate = Route.useNavigate();
  const connect = useConnectAccount();
  const save = useSetAccountAppearance();
  const { openAccountIconPicker } = useUiPreferences();
  const pending = connect.isPending;
  const connected = status.authentication === "authenticated";
  const needsReconnect = status.authentication === "reconnectRequired" || status.syncFailed;
  const connectLabel = needsReconnect ? "Reconnect" : connected ? "Disconnect" : "Connect";
  const name = account.appearance.name;
  const [draft, setDraft] = useState(name);
  const [nameProblem, setNameProblem] = useState<string | null>(null);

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
    // A blank name just goes back; anything else rejected says why.
    if (trimmed !== "" && trimmed !== name) {
      setNameProblem(accountNameProblem(trimmed) ?? null);
    }
    if (trimmed === name || !isValidAccountName(trimmed)) {
      setDraft(name);
      return;
    }
    save.mutate(
      { accountId: account.id, appearance: { name: trimmed } },
      { onError: () => setDraft(name) },
    );
  }

  return (
    <>
      <div className="account-card">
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
            className="account-tile"
            aria-label={`Change the icon of ${name}`}
            disabled={save.isPending}
            onClick={() => openAccountIconPicker(account.id)}
          >
            <AccountMark
              appearance={account.appearance}
              providerLabel={account.providerLabel}
              size={16}
            />
          </button>
          <span className="account-identity-text">
            <Editable
              value={draft}
              disabled={save.isPending}
              activationMode="click"
              submitMode="both"
              maxLength={MAX_ACCOUNT_NAME_CHARS}
              onValueChange={({ value }) => {
                setDraft(value);
                setNameProblem(null);
              }}
              onValueCommit={({ value }) => commitName(value)}
              onValueRevert={() => setDraft(name)}
              aria-label={`Name of ${name}`}
              className="account-name-editable max-w-60"
            >
              <EditableArea className="account-name-area h-[30px]">
                <EditablePreview
                  className="account-name-preview rounded-none border-input bg-background px-2 text-xs font-medium hover:border-ring hover:bg-(--hover)"
                  title="Click to rename"
                />
                <EditableInput
                  aria-invalid={nameProblem !== null}
                  aria-describedby={nameProblem ? `account-name-problem-${account.id}` : undefined}
                  className="account-name-input rounded-none border border-input bg-background px-2 text-xs font-medium focus-visible:ring-1 focus-visible:ring-ring"
                  aria-label={`Name of ${name}`}
                />
              </EditableArea>
            </Editable>
            <small className="account-address">{status.email}</small>
            {nameProblem && (
              <small
                id={`account-name-problem-${account.id}`}
                className="field-problem"
                role="status"
              >
                {nameProblem}
              </small>
            )}
          </span>
          <div className="account-card-side">
            <AccountStatusText standing={standing} />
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
                  <TrashIcon />
                </TooltipTrigger>
                <TooltipContent side="top">Remove account</TooltipContent>
              </Tooltip>
            </div>
          </div>
        </div>
        {(connect.error || save.error) && (
          <p role="alert">{describeError(connect.error ?? save.error)}</p>
        )}
        {status.remoteRevocationPending && (
          <p className="account-note">Google has not confirmed access was revoked.</p>
        )}
      </div>
      {pendingAction && (
        <AccountActionDialog account={status} action={pendingAction} onClose={finishAction} />
      )}
    </>
  );
}
