import {
  Button,
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
  DropdownMenuTrigger,
} from "@hotkey/ui";
import { ChevronDownIcon, UsersIcon } from "@hotkey/ui/icons";
import { useQueryClient } from "@tanstack/react-query";
import { useRouter } from "@tanstack/react-router";
import { type AccountScope, navigateAccountScope } from "../../lib/account-scope";
import { accountCommandIds } from "../../lib/shortcuts/core";
import type { Account } from "../../lib/tauri/generated/bindings";
import { AccountMark } from "../shell/account-mark";
import { useShortcuts } from "../shortcuts/hooks/use-shortcuts";

const ALL = "all";

/** A short form of a shortcut for a menu: "⌥1" rather than "Option + 1". */
function compactKey(label: string): string {
  return label.replace("Option + ", "⌥").replace("Alt + ", "Alt+");
}

type AccountSelectorProps = {
  accounts: Account[];
  scope: AccountScope;
  /** `crumb` is the small trigger in the message list's heading while the sidebar is closed. */
  variant?: "sidebar" | "crumb";
};

/**
 * Chooses which mail the sidebar lists: every account together or one account. It sits right
 * under Compose, as wide as it. With a single account there is nothing to choose, so it is not
 * shown. Choosing opens that scope's Inbox.
 */
export function AccountSelector({ accounts, scope, variant = "sidebar" }: AccountSelectorProps) {
  const queryClient = useQueryClient();
  const router = useRouter();
  const shortcuts = useShortcuts();
  if (accounts.length < 2) {
    return null;
  }
  const value = scope.kind === "all" ? ALL : String(scope.accountId);
  const selected = scope.kind === "account" ? accounts.find((a) => a.id === scope.accountId) : null;

  function choose(next: string) {
    const accountId = next === ALL ? null : Number(next);
    // A failed navigation has already put the previous scope back; the view never changed.
    navigateAccountScope(queryClient, accountId, router).catch(() => undefined);
  }

  return (
    <DropdownMenu>
      <DropdownMenuTrigger
        className={variant === "crumb" ? "account-crumb" : "compose-button account-selector"}
        render={variant === "crumb" ? undefined : <Button variant="outline" />}
        aria-label={`Show mail from: ${selected ? selected.appearance.name : "All Accounts"}`}
      >
        {selected ? (
          <AccountMark appearance={selected.appearance} providerLabel={selected.providerLabel} />
        ) : (
          <UsersIcon size={15} />
        )}
        <span className="account-selector-name">
          {selected ? selected.appearance.name : "All Accounts"}
        </span>
        <ChevronDownIcon
          size={variant === "sidebar" ? 14 : 10}
          className="account-selector-chevron"
        />
      </DropdownMenuTrigger>
      <DropdownMenuContent align="start" sideOffset={4} className="account-selector-menu">
        <DropdownMenuRadioGroup value={value} onValueChange={choose}>
          <DropdownMenuRadioItem value={ALL}>
            <UsersIcon size={15} />
            <span className="account-menu-name">All Accounts</span>
            <kbd className="account-selector-key">
              {compactKey(shortcuts.label("showAllAccounts"))}
            </kbd>
          </DropdownMenuRadioItem>
          {accounts.map((account, index) => (
            <DropdownMenuRadioItem key={account.id} value={String(account.id)}>
              <AccountMark appearance={account.appearance} providerLabel={account.providerLabel} />
              <span className="account-menu-name">{account.appearance.name}</span>
              {accountCommandIds[index] && (
                <kbd className="account-selector-key">
                  {compactKey(shortcuts.label(accountCommandIds[index]))}
                </kbd>
              )}
            </DropdownMenuRadioItem>
          ))}
        </DropdownMenuRadioGroup>
      </DropdownMenuContent>
    </DropdownMenu>
  );
}
