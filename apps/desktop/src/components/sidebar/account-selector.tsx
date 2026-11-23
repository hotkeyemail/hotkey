import { Select, SelectContent, SelectItem, SelectTrigger } from "@hotkey/ui";
import { useQueryClient } from "@tanstack/react-query";
import { useNavigate } from "@tanstack/react-router";
import { type AccountScope, setAccountScope } from "../../lib/account-scope";
import { accountCommandIds } from "../../lib/shortcuts/core";
import type { Account } from "../../lib/tauri/generated/bindings";
import { AccountMark } from "../account-mark";
import { useShortcuts } from "../shortcuts/provider";

const ALL = "all";

type AccountSelectorProps = {
  accounts: Account[];
  scope: AccountScope;
  /** `crumb` is the small trigger in the message list's heading while the sidebar is closed. */
  variant?: "sidebar" | "crumb";
};

/**
 * Chooses which mail the sidebar lists: every account together or one account. With a single
 * account there is nothing to choose, so it is not shown. Choosing opens that scope's Inbox.
 */
export function AccountSelector({ accounts, scope, variant = "sidebar" }: AccountSelectorProps) {
  const queryClient = useQueryClient();
  const navigate = useNavigate();
  const shortcuts = useShortcuts();
  if (accounts.length < 2) {
    return null;
  }
  const value = scope.kind === "all" ? ALL : String(scope.accountId);
  const selected = scope.kind === "account" ? accounts.find((a) => a.id === scope.accountId) : null;

  function choose(next: string | null) {
    if (next === null) {
      return;
    }
    const accountId = next === ALL ? null : Number(next);
    setAccountScope(queryClient, accountId);
    void navigate({ to: "/", search: accountId === null ? {} : { account: accountId } });
  }

  return (
    <Select value={value} onValueChange={choose}>
      <SelectTrigger
        className={variant === "crumb" ? "account-crumb" : "account-selector"}
        aria-label="Show mail from"
      >
        {selected ? (
          <>
            <AccountMark appearance={selected.appearance} providerLabel={selected.providerLabel} />
            <span className="account-selector-name">{selected.appearance.name}</span>
          </>
        ) : (
          <span className="account-selector-name">All Accounts</span>
        )}
      </SelectTrigger>
      <SelectContent alignItemWithTrigger={false} className="account-selector-menu">
        <SelectItem value={ALL}>
          <span>All Accounts</span>
          <kbd className="account-selector-key">{shortcuts.label("showAllAccounts")}</kbd>
        </SelectItem>
        {accounts.map((account, index) => (
          <SelectItem key={account.id} value={String(account.id)}>
            <AccountMark appearance={account.appearance} providerLabel={account.providerLabel} />
            <span>{account.appearance.name}</span>
            {accountCommandIds[index] && (
              <kbd className="account-selector-key">
                {shortcuts.label(accountCommandIds[index])}
              </kbd>
            )}
          </SelectItem>
        ))}
      </SelectContent>
    </Select>
  );
}
