import { Button, Checkbox, Dialog } from "@hotkey/ui";
import { ErrorIcon, InfoIcon } from "@hotkey/ui/icons";
import { useQuery } from "@tanstack/react-query";
import { useId, useState } from "react";
import {
  describeLoss,
  describeRevocation,
  hasUnsentWork,
  readUnsentWork,
} from "../../lib/account-removal";
import { describeError } from "../../lib/error";
import { outgoingQuery } from "../../lib/outgoing";
import type { AccountStatus } from "../../lib/tauri/generated/bindings";
import { useTakeBack } from "../composer/hooks/use-take-back";
import { useDisconnectAccount } from "./hooks/use-disconnect-account";
import { useRemoveAccount } from "./hooks/use-remove-account";
import { useSettle } from "./hooks/use-settle";

export type AccountAction = "disconnect" | "remove";

type Props = {
  account: AccountStatus;
  action: AccountAction;
  /** Called when the dialog closes, whether or not the action ran. */
  onClose: (completed: boolean) => void;
};

/**
 * Confirmation before an account is disconnected or removed.
 *
 * What would be lost comes from Rust's counts, read when the dialog opens. If they cannot be
 * read, the loss is unknown, and the dialog says so instead of implying there is none. Removal
 * needs an explicit acknowledgement whenever something may be lost.
 */
export function AccountActionDialog({ account, action, onClose }: Props) {
  const removing = action === "remove";
  const unsentWork = useQuery({
    queryKey: ["unsent-work", account.id],
    queryFn: () => readUnsentWork(account.id),
    // The counts must describe now, not an earlier visit to this dialog.
    gcTime: 0,
    staleTime: 0,
  });
  const delivery = useQuery({
    ...outgoingQuery(account.id),
    enabled: removing,
    staleTime: 0,
    refetchOnMount: "always",
    // Polls only while a send is still being settled; nothing else here changes on its own.
    refetchInterval: (query) =>
      query.state.data?.some((entry) => entry.state === "sending" || entry.state === "uncertain")
        ? 1000
        : false,
  });
  const unresolved = (delivery.data ?? []).filter(
    (entry) => entry.state === "sending" || entry.state === "uncertain",
  );
  const blockedByUncertainSend = removing && unresolved.length > 0;
  const settle = useSettle();
  const takeBack = useTakeBack();
  const resolving = settle.isPending || takeBack.isPending;
  const remove = useRemoveAccount();
  const disconnect = useDisconnectAccount();
  const [acknowledged, setAcknowledged] = useState(false);
  const acknowledgeId = useId();
  const operation = removing ? remove : disconnect;
  const finished = operation.isSuccess;

  const loss = unsentWork.data ? describeLoss(unsentWork.data) : [];
  const lossIsKnown = unsentWork.isSuccess;
  const mayLoseWork = unsentWork.isError || (unsentWork.data && hasUnsentWork(unsentWork.data));
  const needsAcknowledgement = removing && Boolean(mayLoseWork);
  const canConfirm =
    !operation.isPending &&
    !unsentWork.isPending &&
    (!needsAcknowledgement || acknowledged) &&
    (!removing || delivery.isSuccess) &&
    !resolving &&
    !blockedByUncertainSend &&
    !finished;

  function close() {
    // The dialog can report closing more than once; a running action must not be abandoned.
    if (!operation.isPending && !resolving) {
      onClose(finished);
    }
  }

  function confirm() {
    operation.mutate(account.id);
  }

  const idleLabel = removing ? "Remove account" : "Disconnect";
  const confirmLabel = operation.isPending ? "Working…" : idleLabel;
  const title = removing ? `Remove ${account.email}?` : `Disconnect ${account.email}?`;
  return (
    <Dialog open title={title} onClose={close}>
      <div className="connect-content account-action">
        {finished ? (
          <Outcome removing={removing} revocation={operation.data} />
        ) : (
          <>
            <Explanation removing={removing} />
            <UnsentWorkSummary
              removing={removing}
              loading={unsentWork.isPending}
              failed={unsentWork.isError}
              known={lossIsKnown}
              loss={loss}
            />
            {removing && delivery.isPending && <p role="status">Checking delivery status…</p>}
            {removing && delivery.isError && (
              <p role="alert">
                Delivery status could not be checked. Close this dialog and try again.
              </p>
            )}
            {blockedByUncertainSend && (
              <section className="delivery-recovery" aria-label="Resolve message delivery">
                <p>
                  Confirm delivery before removing this account. Check Sent in your provider, then
                  record what happened here.
                </p>
                {unresolved.map((entry) => (
                  <div key={entry.id} className="delivery-recovery-item">
                    <strong>{entry.subject || "(No subject)"}</strong>
                    {entry.state === "sending" ? (
                      <p role="status">
                        Delivery is being checked. Reconnect if the provider is unavailable.
                      </p>
                    ) : (
                      <div className="account-card-actions">
                        <Button
                          variant="outline"
                          size="sm"
                          disabled={resolving}
                          onClick={() =>
                            settle.mutate(
                              { accountId: account.id, outgoingId: entry.id, action: "markSent" },
                              {
                                onSettled: () => {
                                  void unsentWork.refetch();
                                },
                              },
                            )
                          }
                        >
                          Mark as sent
                        </Button>
                        <Button
                          variant="ghost"
                          size="sm"
                          disabled={resolving}
                          onClick={() =>
                            takeBack.mutate(
                              { accountId: account.id, outgoingId: entry.id, action: "discard" },
                              {
                                onSettled: () => {
                                  void unsentWork.refetch();
                                },
                              },
                            )
                          }
                        >
                          Keep as draft
                        </Button>
                      </div>
                    )}
                  </div>
                ))}
                {(settle.error || takeBack.error) && (
                  <p role="alert">{describeError(settle.error ?? takeBack.error)}</p>
                )}
              </section>
            )}
            {needsAcknowledgement && (
              <label
                htmlFor={acknowledgeId}
                className="flex cursor-default items-center gap-3 border border-input px-3 py-2.5 text-xs"
              >
                <Checkbox
                  id={acknowledgeId}
                  checked={acknowledged}
                  onCheckedChange={(checked) => setAcknowledged(checked)}
                />
                {lossIsKnown
                  ? "I understand this work will be lost."
                  : "I understand anything unsent may be lost."}
              </label>
            )}
            {operation.isError && (
              <p role="alert">
                {describeError(operation.error)}
                {removing && " If the account is still listed, it was not removed."}
              </p>
            )}
          </>
        )}
        <div className="account-card-actions">
          {finished ? (
            <Button onClick={close}>Done</Button>
          ) : (
            <>
              <Button
                variant={removing ? "destructive" : "outline"}
                disabled={!canConfirm}
                onClick={confirm}
              >
                {confirmLabel}
              </Button>
              <Button variant="ghost" disabled={operation.isPending} onClick={close}>
                Cancel
              </Button>
            </>
          )}
        </div>
      </div>
    </Dialog>
  );
}

function Explanation({ removing }: { removing: boolean }) {
  if (removing) {
    return (
      <p>
        This signs Hotkey out of the account, deletes its saved sign-in, and permanently deletes all
        of its mail from this device. Your mail on Gmail is not touched.
      </p>
    );
  }
  return (
    <p>
      This signs Hotkey out of the account and deletes its saved sign-in. Mail and drafts already on
      this device stay readable, but nothing syncs or sends until you reconnect.
    </p>
  );
}

type SummaryProps = {
  removing: boolean;
  loading: boolean;
  failed: boolean;
  known: boolean;
  loss: string[];
};

function UnsentWorkSummary({ removing, loading, failed, known, loss }: SummaryProps) {
  if (loading) {
    return <p role="status">Checking for unsent work…</p>;
  }
  if (failed) {
    return (
      <p role="alert">
        Hotkey could not check this account’s local mail, so it cannot say what is unsent here.
      </p>
    );
  }
  if (known && loss.length === 0) {
    return <p>Nothing is waiting to be sent or confirmed.</p>;
  }
  return (
    <div className="space-y-2">
      <p className="text-xs font-medium">
        {removing ? "These will be lost" : "These stay on this device and wait"}
      </p>
      <ul className="divide-y divide-border border border-input">
        {loss.map((line) => (
          <li key={line} className="flex items-center gap-2.5 px-3 py-2 text-xs">
            {removing ? (
              <ErrorIcon size={14} className="shrink-0 text-destructive" />
            ) : (
              <InfoIcon size={14} className="shrink-0 text-muted-foreground" />
            )}
            {line}
          </li>
        ))}
      </ul>
    </div>
  );
}

function Outcome({
  removing,
  revocation,
}: {
  removing: boolean;
  revocation: Parameters<typeof describeRevocation>[0] | undefined;
}) {
  const revocationMessage = revocation ? describeRevocation(revocation) : null;
  return (
    <div role="status">
      <p>
        {removing ? "The account was removed from this device." : "The account was disconnected."}
      </p>
      {revocationMessage && <p>{revocationMessage}</p>}
    </div>
  );
}
