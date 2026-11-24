import { Status } from "@hotkey/ui";
import type { AccountStanding, Standing } from "../../lib/account-standing";

// Exhaustive so a new standing must choose how it looks.
const variants: Record<Standing, "success" | "info" | "warning" | "destructive" | "default"> = {
  synced: "success",
  syncing: "info",
  offline: "warning",
  disconnected: "default",
  attention: "destructive",
};

/** One short line saying how an account is doing, led by the shared status dot. */
export function AccountStatusText({ standing }: { standing: AccountStanding | undefined }) {
  if (!standing) {
    return null;
  }
  return (
    <span className="account-status-text" data-standing={standing.standing} title={standing.phrase}>
      <Status size="sm" variant={variants[standing.standing]} className="ring-0" />
      <span>{standing.summary}</span>
    </span>
  );
}
