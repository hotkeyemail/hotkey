import { Tooltip, TooltipContent, TooltipTrigger } from "@hotkey/ui";
import { Link } from "@tanstack/react-router";
import { summarizeStandings } from "../../lib/account-standing";
import type { Account } from "../../lib/tauri/generated/bindings";
import { useAccountStandings } from "./hooks/use-standings";

export function SidebarStatusLine({ accounts }: { accounts: Account[] }) {
  const standings = useAccountStandings(accounts);
  if (accounts.length === 0) {
    return null;
  }

  const summary = summarizeStandings(standings);
  const singleStanding = standings.length === 1 ? standings[0] : undefined;
  const settingsLink = (
    <Link
      to="/settings"
      search={({ account, mailbox }) => ({ account, mailbox, section: "accounts" })}
      className="status-line"
      data-tone={summary.tone}
      aria-label={`${summary.text}. Open account settings.`}
    >
      <span className="status-dot" data-active={summary.active} aria-hidden="true" />
      <span className="status-text" data-active={summary.active}>
        {summary.text}
      </span>
    </Link>
  );

  return (
    <div role="status">
      {singleStanding ? (
        <Tooltip>
          <TooltipTrigger render={settingsLink} />
          <TooltipContent>{singleStanding.phrase}</TooltipContent>
        </Tooltip>
      ) : (
        settingsLink
      )}
    </div>
  );
}
