import { Button } from "@hotkey/ui";
import { useQuery } from "@tanstack/react-query";
import { useState } from "react";
import { describeError } from "../../lib/error";
import { mailOutboxQuery, useOrganizeMessage, useResolveMailOperation } from "../../lib/mail";
import type { OutboxOperation } from "../../lib/tauri/generated/bindings";
import { OutgoingChanges } from "./outgoing-changes";

const operationLabels = {
  mailboxChange: "Mailbox change",
  markRead: "Mark as read",
  markUnread: "Mark as unread",
} satisfies Record<OutboxOperation["kind"], string>;

const statusLabels = {
  queued: "Queued locally",
  synced: "Synced",
  failed: "Failed",
  uncertain: "Confirmation unavailable",
  obsolete: "Message removed",
} satisfies Record<OutboxOperation["state"], string>;

export function MailChanges({ accountId, id }: { accountId: number; id: string }) {
  const [previousPages, setPreviousPages] = useState<(string | null)[]>([]);
  const before = previousPages.at(-1) ?? null;
  const query = useQuery(mailOutboxQuery(accountId, before));
  const { data } = query;
  const undo = useOrganizeMessage();
  const resolve = useResolveMailOperation(accountId);
  const pending = undo.isPending || resolve.isPending;
  const actionError = undo.error ?? resolve.error;

  return (
    <section className="mail-changes" aria-label="Mail changes" id={id}>
      <OutgoingChanges accountId={accountId} />
      {query.isPending && <p role="status">Loading mail changes…</p>}
      {query.isError && (
        <p role="alert">
          {describeError(query.error)}{" "}
          <Button variant="outline" size="sm" onClick={() => void query.refetch()}>
            Reload
          </Button>
        </p>
      )}
      {actionError && <p role="alert">{describeError(actionError)}</p>}
      {data && !data.canPush && data.entries.some((entry) => entry.state === "queued") && (
        <p>Provider writes are unavailable. Queued changes stay on this device.</p>
      )}
      {data?.entries.length === 0 && <p>No mail changes on this page.</p>}
      {data && data.entries.length > 0 && (
        <ul>
          {data.entries.map((entry) => (
            <li key={entry.id}>
              <div className="account-card-details">
                <strong className="mail-change-subject">{entry.subject || "(No subject)"}</strong>
                <small className="mail-change-status">
                  {operationLabels[entry.kind]} · {statusLabels[entry.state]}
                </small>
              </div>
              <div className="account-card-actions">
                {entry.canUndo && (
                  <Button
                    variant="outline"
                    size="sm"
                    disabled={pending}
                    onClick={() => {
                      resolve.reset();
                      undo.mutate({
                        accountId,
                        messageId: entry.messageId,
                        change: { kind: "undo", operationId: entry.id },
                      });
                    }}
                  >
                    Undo
                  </Button>
                )}
                {entry.state === "failed" && (
                  <>
                    <Button
                      variant="outline"
                      size="sm"
                      disabled={pending}
                      onClick={() => {
                        undo.reset();
                        resolve.mutate({ id: entry.id, resolution: "retry" });
                      }}
                    >
                      Retry
                    </Button>
                    <Button
                      variant="ghost"
                      size="sm"
                      disabled={pending}
                      onClick={() => {
                        undo.reset();
                        resolve.mutate({ id: entry.id, resolution: "discard" });
                      }}
                    >
                      Discard
                    </Button>
                  </>
                )}
              </div>
            </li>
          ))}
        </ul>
      )}
      {(before !== null || data?.older) && (
        <div className="account-card-actions">
          {before !== null && (
            <Button
              variant="outline"
              size="sm"
              onClick={() => setPreviousPages((pages) => pages.slice(0, -1))}
            >
              Newer
            </Button>
          )}
          {data?.older && (
            <Button
              variant="outline"
              size="sm"
              onClick={() => setPreviousPages((pages) => [...pages, data.older])}
            >
              Older
            </Button>
          )}
        </div>
      )}
    </section>
  );
}
