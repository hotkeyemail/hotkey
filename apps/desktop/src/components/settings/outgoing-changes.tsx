import { Button } from "@hotkey/ui";
import { useQuery } from "@tanstack/react-query";
import { useState } from "react";
import {
  describeOutgoingError,
  outgoingQuery,
  outgoingStatusExplanations,
  outgoingStatusLabels,
  type SettleAction,
  type TakeBackAction,
  useSettle,
} from "../../lib/outgoing";
import type { OutgoingMessage } from "../../lib/tauri/generated/bindings";
import { useComposerControls } from "../composer/provider";

/**
 * Messages being sent, next to the organizing changes. Rust reports each message's state
 * and what can be done about it; this list only presents those answers.
 */
export function OutgoingChanges({ accountId }: { accountId: number }) {
  const query = useQuery(outgoingQuery(accountId));
  const composer = useComposerControls();
  const settle = useSettle();
  const [takingBack, setTakingBack] = useState(false);
  const [actionError, setActionError] = useState("");
  const pending = takingBack || settle.isPending;

  async function takeBack(entry: OutgoingMessage, action: TakeBackAction) {
    setActionError("");
    setTakingBack(true);
    const failure = await composer.takeBack(accountId, entry.id, action);
    setTakingBack(false);
    if (failure) {
      setActionError(failure);
    }
  }

  async function settleMessage(entry: OutgoingMessage, action: SettleAction) {
    setActionError("");
    try {
      await settle.mutateAsync({ accountId, outgoingId: entry.id, action });
    } catch (error) {
      setActionError(describeOutgoingError(error));
    }
  }

  const entries = query.data ?? [];
  return (
    <section aria-label="Outgoing messages" className="outgoing-changes">
      {query.isError && (
        <p role="alert">
          {describeOutgoingError(query.error)}{" "}
          <Button variant="outline" size="sm" onClick={() => void query.refetch()}>
            Reload
          </Button>
        </p>
      )}
      {actionError && <p role="alert">{actionError}</p>}
      {entries.length > 0 && (
        <ul>
          {entries.map((entry) => {
            const explanation = outgoingStatusExplanations[entry.state];
            return (
              <li key={entry.id}>
                <div className="account-card-details">
                  <strong className="mail-change-subject">{entry.subject || "(No subject)"}</strong>
                  <small className="mail-change-status">
                    Sending to {entry.recipients || "no recipients"} ·{" "}
                    {outgoingStatusLabels[entry.state]}
                  </small>
                  {explanation && <small className="mail-change-explanation">{explanation}</small>}
                </div>
                <div className="account-card-actions">
                  {entry.canUndo && (
                    <Button
                      variant="outline"
                      size="sm"
                      disabled={pending}
                      onClick={() => void takeBack(entry, "undo")}
                    >
                      Undo
                    </Button>
                  )}
                  {entry.canSendAgain && (
                    <Button
                      variant="outline"
                      size="sm"
                      disabled={pending}
                      onClick={() => void settleMessage(entry, "sendAgain")}
                    >
                      Send again
                    </Button>
                  )}
                  {entry.canMarkSent && (
                    <Button
                      variant="outline"
                      size="sm"
                      disabled={pending}
                      onClick={() => void settleMessage(entry, "markSent")}
                    >
                      Mark as sent
                    </Button>
                  )}
                  {entry.canDiscard && (
                    <Button
                      variant="ghost"
                      size="sm"
                      title="Take this message back into the composer"
                      disabled={pending}
                      onClick={() => void takeBack(entry, "discard")}
                    >
                      Discard
                    </Button>
                  )}
                </div>
              </li>
            );
          })}
        </ul>
      )}
    </section>
  );
}
