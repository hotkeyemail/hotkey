import {
  Button,
  Collapsible,
  CollapsibleContent,
  CollapsibleTrigger,
  SidebarGroup,
} from "@hotkey/ui";
import { AddIcon, ChevronRightIcon } from "@hotkey/ui/icons";
import { useQueryClient } from "@tanstack/react-query";
import { useAccountStatus } from "../../lib/mail";
import { isAccountCollapsed, setAccountCollapsed } from "../../lib/sidebar";
import type { Account } from "../../lib/tauri/generated/bindings";
import { useUiPreferences } from "../ui-preferences";
import { AccountSyncIcon } from "./account-sync-icon";
import { SidebarMailboxes } from "./mailboxes";

type ByAccountProps = {
  accounts: Account[];
  /** The account whose mailbox is on screen; its entries can be current. */
  viewedAccountId: number | null;
  /** The mailbox being shown, or `undefined` for the Inbox. */
  mailboxId: number | undefined;
  /** The folder being shown by path, when it has no mailbox of its own. */
  folder: string | undefined;
  inInbox: boolean;
  inDrafts: boolean;
};

/**
 * One foldable section per account, each holding that account's own Inbox, folders and labels.
 * The header carries the account's sync state; sections start unfolded.
 */
export function SidebarByAccount({
  accounts,
  viewedAccountId,
  mailboxId,
  folder,
  inInbox,
  inDrafts,
}: ByAccountProps) {
  const queryClient = useQueryClient();
  const { setOverlay, stored } = useUiPreferences();
  const status = useAccountStatus();
  const collapsedAccounts = stored.values.collapsedAccounts;
  return (
    <>
      {accounts.map((account) => {
        const viewed = account.id === viewedAccountId;
        const address = status.data?.accounts.find((item) => item.id === account.id)?.email;
        return (
          <Collapsible
            key={account.id}
            className="account-section"
            open={!isAccountCollapsed(collapsedAccounts, account.id)}
            onOpenChange={(open) => setAccountCollapsed(queryClient, account.id, !open)}
          >
            <CollapsibleTrigger className="account-header">
              <AccountSyncIcon accountId={account.id} />
              <span className="account-name">{address ?? account.label}</span>
              <ChevronRightIcon className="account-chevron" size={12} />
            </CollapsibleTrigger>
            <CollapsibleContent>
              <SidebarMailboxes
                account={account}
                mailboxId={viewed ? mailboxId : undefined}
                folder={viewed ? folder : undefined}
                inInbox={viewed && inInbox}
                inDrafts={viewed && inDrafts}
              />
            </CollapsibleContent>
          </Collapsible>
        );
      })}
      <SidebarGroup className="account-add">
        <Button
          variant="ghost"
          size="sm"
          onClick={() => setOverlay("connect")}
          aria-label={accounts.length === 0 ? "Connect Gmail" : "Connect an account"}
        >
          <AddIcon size={14} />
          {accounts.length === 0 ? "Connect Gmail" : "Add account"}
        </Button>
      </SidebarGroup>
    </>
  );
}
