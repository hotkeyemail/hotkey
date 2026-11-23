import { ErrorIcon as ErrorMark } from "@hotkey/ui/icons";
import { useQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import {
  attentionQuery,
  describeAttention,
  firstAccountNeedingAttention,
  totalAttention,
} from "../lib/attention";

/**
 * A persistent notice, in the shell so it shows on every screen, while organizing changes or
 * messages are stuck waiting for the person. It links to Settings → Accounts, which opens the
 * account's mail changes where Retry, Send again, Mark as sent and Discard live. It vanishes by
 * itself once Rust reports nothing stuck. Counts come from Rust and refresh with mail changes.
 */
export function AttentionIndicator() {
  const attention = useQuery(attentionQuery);
  const entries = attention.data ?? [];
  const accountId = firstAccountNeedingAttention(entries);
  const description = describeAttention(entries);
  // The live region is always present, so a notice appearing later is announced.
  return (
    <div role="status" className="attention-slot">
      {accountId !== null && (
        <Link
          to="/settings"
          search={{ section: "mailChanges", account: accountId }}
          className="attention-indicator"
          aria-label={`${description}. Open mail changes.`}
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
