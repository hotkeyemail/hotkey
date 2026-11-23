import { Tooltip, TooltipContent, TooltipTrigger } from "@hotkey/ui";
import { InfoIcon } from "@hotkey/ui/icons";
import { Link } from "@tanstack/react-router";
import { summarizeStandings } from "../../lib/account-standing";
import type { Account } from "../../lib/tauri/generated/bindings";
import { AccountMark } from "../account-mark";
import { useAccountStandings } from "./use-standings";

/**
 * A gray line saying how many accounts are connected, syncing or in need of attention. It
 * pulses while mail is syncing. Hovering or focusing it swaps the line for a transparent list of
 * the accounts, each with a badge whose tooltip says exactly how that account is doing.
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
              <AccountMark appearance={account.appearance} providerLabel={account.providerLabel} />
              <span className="status-name">{account.appearance.name}</span>
              {standing && (
                <Tooltip>
                  <TooltipTrigger
                    render={
                      standing.standing === "attention" ? (
                        <Link
                          to="/settings"
                          search={{ section: "accounts" }}
                          className="status-badge"
                          data-standing={standing.standing}
                          aria-label={`${account.appearance.name}: ${standing.phrase}`}
                        />
                      ) : (
                        <button
                          type="button"
                          className="status-badge"
                          data-standing={standing.standing}
                          aria-label={`${account.appearance.name}: ${standing.phrase}`}
                        />
                      )
                    }
                  />
                  <TooltipContent side="right">{standing.phrase}</TooltipContent>
                </Tooltip>
              )}
            </li>
          );
        })}
      </ul>
    </fieldset>
  );
}
