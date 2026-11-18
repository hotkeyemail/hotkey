import { Button, SidebarGroup, SidebarGroupLabel } from "@hotkey/ui";
import { AddIcon } from "@hotkey/ui/icons";
import { Link } from "@tanstack/react-router";
import { useAccountStatus } from "../lib/mail";
import type { Account, AccountStatus, SyncActivity } from "../lib/tauri/generated/bindings";
import { useUiPreferences } from "./ui-preferences";

const activityLabel = {
  checkingMailboxes: "Checking folders and labels",
  checkingForChanges: "Looking for new mail and changes",
  downloadingInbox: "Downloading your Inbox first",
  reconcilingMailbox: "Comparing saved mail with Gmail",
  downloadingRecentHeaders: "Fetching senders and subjects for recent mail",
  downloadingBodies: "Downloading full message text",
  downloadingOlderMail: "Downloading older message details",
  waitingForNextCheck: "Waiting for the next mail check",
  downloadsPaused: "Background downloads paused",
} satisfies Record<SyncActivity, string>;

function accountActivity(account: AccountStatus): string {
  switch (account.authentication) {
    case "disconnected":
      return "Disconnected · saved mail is available";
    case "connecting":
      return "Waiting for Google sign-in";
    case "reconnectRequired":
      return "Reconnect Gmail to resume sync";
    case "credentialsUnavailable":
      return "Saved sign-in is unavailable";
    case "authenticated":
      if (account.syncFailed) {
        return "Sync stopped · open Accounts settings";
      }
      if (account.connection === "offline") {
        return "Couldn’t reach Gmail · waiting to retry";
      }
      return account.syncActivity ? activityLabel[account.syncActivity] : "Starting mail sync";
  }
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
          let activity = status.isError ? "Sync status unavailable" : "Reading sync status…";
          if (accountStatus) {
            activity = accountActivity(accountStatus);
          }
          return (
            <div className="sidebar-account" key={account.id}>
              <Link
                className="account-item"
                data-selected={selected}
                aria-current={selected && inInbox ? "page" : undefined}
                to="/"
                search={{ account: account.id, starred: starredOnly || undefined }}
              >
                <span className="account-monogram" aria-hidden="true">
                  {account.label.charAt(0).toUpperCase()}
                </span>
                <span className="account-name">{account.label}</span>
              </Link>
              <p className="account-activity" aria-live={selected && inInbox ? "polite" : "off"}>
                {activity}
              </p>
            </div>
          );
        })}
      </nav>
    </SidebarGroup>
  );
}
