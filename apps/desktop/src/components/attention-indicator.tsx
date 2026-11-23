import { ErrorIcon as ErrorMark } from "@hotkey/ui/icons";
import { useQuery } from "@tanstack/react-query";
import {
  attentionQuery,
  describeAttention,
  firstAccountNeedingAttention,
  totalAttention,
} from "../lib/attention";

/** Persistent notice while organizing changes or outgoing messages need attention. */
export function AttentionIndicator() {
  const attention = useQuery(attentionQuery);
  const entries = attention.data ?? [];
  const accountId = firstAccountNeedingAttention(entries);
  const description = describeAttention(entries);
  // The live region is always present, so a notice appearing later is announced.
  return (
    <div role="status" className="attention-slot">
      {accountId !== null && (
        <div className="attention-indicator">
          <ErrorMark size={14} />
          <span>{description}</span>
          <span className="attention-count" aria-hidden="true">
            {totalAttention(entries)}
          </span>
        </div>
      )}
    </div>
  );
}
