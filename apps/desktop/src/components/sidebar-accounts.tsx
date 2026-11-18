import { Button, SidebarGroup, SidebarGroupLabel } from "@hotkey/ui";
import {
  AddIcon,
  CheckIcon,
  CloudOffIcon,
  ErrorIcon,
  InfoIcon,
  RefreshCwIcon,
} from "@hotkey/ui/icons";
import { Link } from "@tanstack/react-router";
import { useId } from "react";
import { useAccountStatus } from "../lib/mail";
import type { Account, AccountStatus, SyncActivity } from "../lib/tauri/generated/bindings";
import { useUiPreferences } from "./ui-preferences";

const activityLabel = {
  checkingMailboxes: "Checking folders and labels",
  checkingForChanges: "Looking for new mail and changes",
  downloadingInbox: "Downloading the first batch of Inbox mail",
  reconcilingMailbox: "Comparing saved mail with Gmail",
  downloadingRecentHeaders: "Fetching senders and subjects for recent mail",
  downloadingBodies: "Downloading full message text",
  downloadingOlderMail: "Downloading older message details",
  waitingForNextCheck: "Waiting for the next mail check",
  downloadsPaused: "Background downloads paused",
} satisfies Record<SyncActivity, string>;

function accountIndicator(account: AccountStatus | undefined, unavailable: boolean) {
  if (!account) {
    return unavailable
      ? { icon: ErrorIcon, state: "error", label: "Sync status unavailable" }
      : { icon: InfoIcon, state: "idle", label: "Reading sync status…" };
  }

  switch (account.authentication) {
    case "disconnected":
      return {
        icon: CloudOffIcon,
        state: "offline",
        label: "Disconnected. Saved mail is available.",
      };
    case "connecting":
      return { icon: CloudOffIcon, state: "offline", label: "Waiting for Google sign-in" };
    case "reconnectRequired":
      return { icon: ErrorIcon, state: "error", label: "Reconnect Gmail in Accounts settings" };
    case "credentialsUnavailable":
      return { icon: ErrorIcon, state: "error", label: "Saved sign-in is unavailable" };
    case "authenticated": {
      if (account.syncFailed) {
        return { icon: ErrorIcon, state: "error", label: "Sync stopped. Open Accounts settings." };
      }
      if (account.connection === "offline") {
        return {
          icon: CloudOffIcon,
          state: "offline",
          label: "Couldn’t reach Gmail. Waiting to retry.",
        };
      }
      const activity = account.syncActivity;
      if (!activity) {
        return { icon: InfoIcon, state: "idle", label: "Preparing to check mail" };
      }
      if (activity === "waitingForNextCheck") {
        return { icon: CheckIcon, state: "idle", label: activityLabel[activity] };
      }
      if (activity === "downloadsPaused") {
        return { icon: InfoIcon, state: "idle", label: activityLabel[activity] };
      }
      return { icon: RefreshCwIcon, state: "working", label: activityLabel[activity] };
    }
  }
}

function AccountRow({
  account,
  indicator,
  selected,
  current,
  starredOnly,
}: {
  account: Account;
  indicator: ReturnType<typeof accountIndicator>;
  selected: boolean;
  current: boolean;
  starredOnly: boolean;
}) {
  const descriptionId = useId();
  const Icon = indicator.icon;

  return (
    <div>
      <Link
        className="account-item"
        data-selected={selected}
        aria-current={current ? "page" : undefined}
        aria-describedby={descriptionId}
        title={indicator.label}
        to="/"
        search={{ account: account.id, starred: starredOnly || undefined }}
      >
        <span className="account-monogram" aria-hidden="true">
          {account.label.charAt(0).toUpperCase()}
        </span>
        <span className="account-name">{account.label}</span>
        <span className="account-indicator" data-state={indicator.state} aria-hidden="true">
          <Icon />
        </span>
      </Link>
      <span id={descriptionId} className="sr-only" aria-live={current ? "polite" : "off"}>
        {indicator.label}
      </span>
    </div>
  );
}

export function SidebarAccounts({
  accounts,
  selectedId,
  starredOnly,
  inInbox,
}: {
  accounts: Account[];
  selectedId: number | null;
  starredOnly: boolean;
  inInbox: boolean;
}) {
  const { setOverlay } = useUiPreferences();
  const status = useAccountStatus();
  return (
    <SidebarGroup className="account-section">
      <SidebarGroupLabel className="section-label">
        Accounts
        {accounts.length > 0 && (
          <Button
            variant="ghost"
            size="icon-sm"
            aria-label="Connect an account"
            onClick={() => setOverlay("connect")}
          >
            <AddIcon size={14} />
          </Button>
        )}
      </SidebarGroupLabel>
      {accounts.length === 0 && (
        <Button variant="ghost" size="sm" onClick={() => setOverlay("connect")}>
          Connect Gmail
        </Button>
      )}
      <nav aria-label="Mail accounts">
        {accounts.map((account) => {
          const accountStatus = status.data?.accounts.find((item) => item.id === account.id);
          const selected = selectedId === account.id;
          return (
            <AccountRow
              key={account.id}
              account={account}
              indicator={accountIndicator(accountStatus, status.isError)}
              selected={selected}
              current={selected && inInbox}
              starredOnly={starredOnly}
            />
          );
        })}
      </nav>
    </SidebarGroup>
  );
}
