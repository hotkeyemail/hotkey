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
    <main className="outbox-page">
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
              <li key={`${account.id}:${entry.id}`}>
                <div className="message-row">
                  <div className="row-sender">
                    <strong>{entry.recipients}</strong>
                    <span className="row-account ms-auto">{account.appearance.name}</span>
                  </div>
                  <div className="row-subject">{entry.subject || "(No subject)"}</div>
                  <p className="block">{outgoingStatusLabels[entry.state]}</p>
                  {outgoingStatusExplanations[entry.state] && (
                    <p className="block">{outgoingStatusExplanations[entry.state]}</p>
                  )}
                </div>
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
