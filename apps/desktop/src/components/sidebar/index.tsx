import { useQuery } from "@tanstack/react-query";
import { type UnifiedRole, unifiedRoles } from "../../lib/conversations";
import { useAccountStatus } from "../../lib/mail";
import { mailboxesQuery } from "../../lib/mailboxes";
import type { Account } from "../../lib/tauri/generated/bindings";
import { useUiPreferences } from "../ui-preferences";
import { AccountSyncList } from "./account-sync-list";
import { SidebarByAccount } from "./by-account";
import { SidebarGrouped } from "./grouped";

type SidebarNavigationProps = {
  accounts: Account[];
  /** The account whose mailbox is on screen. */
  viewedAccount: Account | undefined;
  /** The mailbox being shown, or `undefined` for the Inbox. */
  mailboxId: number | undefined;
  /** The role being shown merged across accounts, if the view is one. */
  unified: UnifiedRole | undefined;
  inInbox: boolean;
  inDrafts: boolean;
};

/**
 * The sidebar's mail navigation in the layout the person chose: a foldable section per
 * account, or one merged set of folders.
 */
export function SidebarNavigation({
  accounts,
  viewedAccount,
  mailboxId,
  unified,
  inInbox,
  inDrafts,
}: SidebarNavigationProps) {
  const { sidebarLayout } = useUiPreferences();
  const status = useAccountStatus();
  const mailboxes = useQuery({
    ...mailboxesQuery(viewedAccount?.id ?? 0),
    enabled: viewedAccount !== undefined && sidebarLayout === "grouped",
  });
  if (sidebarLayout === "accounts") {
    return (
      <SidebarByAccount
        accounts={accounts}
        viewedAccountId={viewedAccount?.id ?? null}
        mailboxId={mailboxId}
        inInbox={inInbox && unified === undefined}
        inDrafts={inDrafts}
      />
    );
  }
  // An account's own Inbox or role folder lights the matching merged folder.
  const viewedRole = mailboxes.data?.find((mailbox) => mailbox.id === mailboxId)?.role;
  const shownRole = unifiedRoles.find((role) => role === viewedRole);
  const accountRole = mailboxId === undefined ? "inbox" : shownRole;
  const activeRole = unified ?? (inInbox ? accountRole : undefined);
  return (
    <SidebarGrouped
      accounts={accounts}
      activeRole={activeRole}
      viewedAccount={viewedAccount}
      address={status.data?.accounts.find((item) => item.id === viewedAccount?.id)?.email}
      inDrafts={inDrafts}
    />
  );
}

export { AccountSyncList };
