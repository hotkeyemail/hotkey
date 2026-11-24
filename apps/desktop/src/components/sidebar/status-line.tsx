import { summarizeStandings } from "../../lib/account-standing";
import type { Account } from "../../lib/tauri/generated/bindings";
import { useAccountStandings } from "./use-standings";

/**
 * A gray line saying how the connected accounts are doing: one account in its own words, several
 * counted. It pulses while mail is syncing and turns red when something needs the person.
 */
export function SidebarStatusLine({ accounts }: { accounts: Account[] }) {
  const standings = useAccountStandings(accounts);
  if (accounts.length === 0) {
    return null;
  }
  const summary = summarizeStandings(standings);
  return (
    <div className="status-line" data-tone={summary.tone} role="status">
      <span className="status-dot" data-active={summary.active} aria-hidden="true" />
      <span className="status-text" data-active={summary.active}>
        {summary.text}
      </span>
    </div>
  );
}
