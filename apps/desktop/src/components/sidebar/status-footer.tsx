import { InfoIcon } from "@hotkey/ui/icons";
import { summarizeStandings } from "../../lib/account-standing";
import type { Account } from "../../lib/tauri/generated/bindings";
import { AccountMark } from "../account-mark";
import { AccountStatusText } from "../accounts/status-text";
import { useAccountStandings } from "./use-standings";

/**
 * A gray line saying how many accounts are connected, syncing or in need of attention. It
 * pulses while mail is syncing. Hovering or focusing it swaps the line for a transparent list of
 * the accounts, with a readable identity and state for each.
 */
export function SidebarStatusFooter({ accounts }: { accounts: Account[] }) {
  const standings = useAccountStandings(accounts);
  if (accounts.length === 0) {
    return null;
  }
  const summary = summarizeStandings(standings);
  return (
    // biome-ignore lint/a11y/noNoninteractiveTabindex: the footer is focusable so keyboard users can open the account list
    <fieldset className="status-footer" tabIndex={0} aria-label="Account status">
      <div className="status-line" data-tone={summary.tone}>
        <span className="status-text" data-active={summary.active} role="status">
          {summary.text}
        </span>
        <InfoIcon size={12} className="status-hint" />
      </div>
      <ul className="status-list" aria-label="Accounts">
        {accounts.map((account) => {
          const standing = standings.find((item) => item.accountId === account.id);
          return (
            <li key={account.id}>
              <span className="status-account-icon">
                <AccountMark
                  appearance={account.appearance}
                  providerLabel={account.providerLabel}
                  size={16}
                />
              </span>
              <span className="status-item-text">
                <span className="status-name">{account.appearance.name}</span>
                <span className="status-address" title={account.label}>
                  {account.label}
                </span>
                <AccountStatusText standing={standing} />
              </span>
            </li>
          );
        })}
      </ul>
    </fieldset>
  );
}
