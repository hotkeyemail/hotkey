import type { AccountScope } from "../../lib/account-scope";
import type { Account } from "../../lib/tauri/generated/bindings";
import { SidebarFixedRows } from "./fixed-rows";
import { SidebarFolders } from "./folders";
import type { SidebarView } from "./view-state";

type SidebarNavigationProps = {
  accounts: Account[];
  scope: AccountScope;
  view: SidebarView;
};

/**
 * The sidebar's mail navigation: the basic folders every provider has and,
 * below them the folders the person made. The scope (All Accounts or one account) decides
 * whose mail every row lists.
 */
export function SidebarNavigation({ accounts, scope, view }: SidebarNavigationProps) {
  return (
    <>
      <SidebarFixedRows accounts={accounts} scope={scope} view={view} />
      <SidebarFolders accounts={accounts} scope={scope} view={view} />
    </>
  );
}

export { AccountSelector } from "./account-selector";
export { SidebarStatusFooter } from "./status-footer";
export type { SidebarView } from "./view-state";
