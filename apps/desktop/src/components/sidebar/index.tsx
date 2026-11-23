import type { AccountScope } from "../../lib/account-scope";
import type { Account } from "../../lib/tauri/generated/bindings";
import { AccountSelector } from "./account-selector";
import { SidebarFixedRows } from "./fixed-rows";
import { SidebarFolders } from "./folders";
import type { SidebarView } from "./view-state";

type SidebarNavigationProps = {
  accounts: Account[];
  scope: AccountScope;
  view: SidebarView;
};

/**
 * The sidebar's mail navigation: an account selector, the basic folders every provider has, and
 * below them the folders the person made. The scope (All Accounts or one account) decides
 * whose mail every row lists.
 */
export function SidebarNavigation({ accounts, scope, view }: SidebarNavigationProps) {
  return (
    <>
      <div className="sidebar-scope">
        <AccountSelector accounts={accounts} scope={scope} />
      </div>
      <SidebarFixedRows accounts={accounts} scope={scope} view={view} />
      <SidebarFolders accounts={accounts} scope={scope} view={view} />
    </>
  );
}

export { SidebarStatusFooter } from "./status-footer";
export type { SidebarView } from "./view-state";
