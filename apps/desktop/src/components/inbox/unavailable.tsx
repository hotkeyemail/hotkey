import { Button } from "@hotkey/ui";
import { ErrorIcon } from "@hotkey/ui/icons";
import { Link, useRouter } from "@tanstack/react-router";
import { useState } from "react";
import { describeTransportError } from "../../lib/error";
import { useSettingsAddress } from "../settings/hooks/use-settings-address";
import { RouteState } from "../shell/route-state";

/**
 * Shown in place of the mailbox when the account's local mail could not be opened. The
 * sidebar, other accounts and Settings stay usable, so the person can try again, switch
 * account, or remove the broken one. Nothing is deleted by this state.
 */
export function MailboxUnavailable({ accountId }: { accountId: number }) {
  const router = useRouter();
  const settingsAddress = useSettingsAddress();
  const [retrying, setRetrying] = useState(false);
  const [retryError, setRetryError] = useState<string | null>(null);

  async function retry() {
    setRetrying(true);
    setRetryError(null);
    try {
      await router.invalidate({ sync: true });
    } catch {
      setRetryError(describeTransportError());
    } finally {
      setRetrying(false);
    }
  }

  return (
    <RouteState
      role="alert"
      label="Mailbox unavailable"
      icon={<ErrorIcon size={26} />}
      title="This account’s mail couldn’t be opened."
      description={
        retryError ??
        "Its local storage failed to open. Your mail on Gmail is untouched, and other accounts still work. Try again, or restart Hotkey."
      }
    >
      <Button onClick={() => void retry()} disabled={retrying}>
        {retrying ? "Trying again…" : "Try again"}
      </Button>
      <Button
        variant="outline"
        render={
          <Link
            to="/settings"
            search={settingsAddress({ section: "accounts", account: accountId })}
          />
        }
      >
        Account settings
      </Button>
    </RouteState>
  );
}
