import { ErrorIcon as ErrorMark } from "@hotkey/ui/icons";
import { useQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import {
  attentionQuery,
  describeAttention,
  firstAccountNeedingAttention,
  totalAttention,
} from "../../lib/attention";
import { useSettingsAddress } from "../settings/hooks/use-settings-address";

/**
 * A persistent notice, in the shell so it shows on every screen, while organizing changes or
 * outgoing messages need attention. It opens the first such account in Settings → Accounts.
 */
export function AttentionIndicator() {
  const settingsAddress = useSettingsAddress();
  const attention = useQuery(attentionQuery);
  const entries = attention.data ?? [];
  const accountId = firstAccountNeedingAttention(entries);
  const description = describeAttention(entries);
  return (
    <div role="status" className="attention-slot">
      {accountId !== null && (
        <Link
          to="/settings"
          search={settingsAddress({ section: "accounts" })}
          className="attention-indicator"
          aria-label={`${description}. Open account settings.`}
        >
          <ErrorMark size={14} />
          <span>{description}</span>
          <span className="attention-count" aria-hidden="true">
            {totalAttention(entries)}
          </span>
        </Link>
      )}
    </div>
  );
}
