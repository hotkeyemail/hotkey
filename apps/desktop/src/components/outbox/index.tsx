import { Button } from "@hotkey/ui";
import { SentIcon } from "@hotkey/ui/icons";
import { useQueries } from "@tanstack/react-query";
import { describeError } from "../../lib/error";
import {
  outgoingStatusExplanations,
  outgoingStatusLabels,
  pendingDeliveryQuery,
} from "../../lib/outgoing";
import type { Account } from "../../lib/tauri/generated/bindings";

export function Outbox({ accounts }: { accounts: Account[] }) {
  const queues = useQueries({
    queries: accounts.map((account) => pendingDeliveryQuery(account.id)),
  });
  const loading = queues.some((queue) => queue.isPending);
  const failed = queues.filter((queue) => queue.isError);
  const messages = accounts.flatMap((account, index) =>
    (queues[index]?.data ?? []).map((entry) => ({ account, entry })),
  );

  return (
    <main className="drafts-page">
      <section className="mailbox" aria-label="Outbox">
        <header className="mailbox-heading" data-tauri-drag-region="deep">
          <div>
            <h1>Outbox</h1>
            <span className="mailbox-count">{messages.length}</span>
          </div>
        </header>
        {loading && (
          <p role="status" className="px-4 py-2">
            Checking outgoing mail…
          </p>
        )}
        {failed.length > 0 && (
          <div className="flex items-center gap-3 px-4 py-2">
            <p role="alert">{describeError(failed[0]?.error)}</p>
            <Button
              size="sm"
              variant="outline"
              onClick={() => void Promise.all(failed.map((queue) => queue.refetch()))}
            >
              Retry
            </Button>
          </div>
        )}
        {messages.length > 0 && (
          <ul className="inbox-list" aria-label="Outgoing messages">
            {messages.map(({ account, entry }) => (
              <li key={`${account.id}:${entry.id}`} className="border-b border-border px-4 py-3">
                <div className="row-sender">
                  <strong>{entry.recipients}</strong>
                  <span>{account.appearance.name}</span>
                </div>
                <div className="row-subject">{entry.subject || "(No subject)"}</div>
                <p>{outgoingStatusLabels[entry.state]}</p>
                {outgoingStatusExplanations[entry.state] && (
                  <p>{outgoingStatusExplanations[entry.state]}</p>
                )}
              </li>
            ))}
          </ul>
        )}
        {!loading && failed.length === 0 && messages.length === 0 && (
          <div className="empty-state">
            <SentIcon />
            <h2>Outbox is empty</h2>
          </div>
        )}
      </section>
    </main>
  );
}
