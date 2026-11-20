import { useAccountStatus } from "../../lib/mail";
import type { Account } from "../../lib/tauri/generated/bindings";
import { AccountSyncIcon } from "./account-sync-icon";

/**
 * A quiet list of the accounts with their sync state, for the layout that has no account
 * sections. Informational: nothing here navigates or counts.
 */
export function AccountSyncList({ accounts }: { accounts: Account[] }) {
  const status = useAccountStatus();
  if (accounts.length === 0) {
    return null;
  }
  return (
    <ul className="account-sync-list" aria-label="Accounts">
      {accounts.map((account) => (
        <li key={account.id}>
          <AccountSyncIcon accountId={account.id} announce />
          <span className="account-name">
            {status.data?.accounts.find((item) => item.id === account.id)?.email ?? account.label}
          </span>
        </li>
      ))}
    </ul>
  );
}
