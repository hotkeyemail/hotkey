import { Button, Dialog } from "@hotkey/ui";
import { useQuery } from "@tanstack/react-query";
import { useState } from "react";
import {
  describeLoss,
  describeRevocation,
  hasUnsentWork,
  readUnsentWork,
  useRemoveAccount,
} from "../../lib/account-removal";
import { attentionQuery } from "../../lib/attention";
import { describeError } from "../../lib/error";
import { useDisconnectAccount } from "../../lib/mail";
import type { AccountStatus } from "../../lib/tauri/generated/bindings";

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
  const attention = useQuery(attentionQuery);
  // A message that may or may not have been sent has to be reconciled before the account goes,
  // or the person could never learn whether it reached anyone.
  const uncertainSends =
    attention.data?.find((entry) => entry.accountId === account.id)?.uncertainMessages ?? 0;
  const blockedByUncertainSend = removing && uncertainSends > 0;
  const remove = useRemoveAccount();
  const disconnect = useDisconnectAccount();
  const [acknowledged, setAcknowledged] = useState(false);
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
    (!removing || attention.isSuccess) &&
    !blockedByUncertainSend &&
    !finished;

  function close() {
    // The dialog can report closing more than once; a running action must not be abandoned.
    if (!operation.isPending) {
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
            {removing && attention.isPending && <p role="status">Checking delivery status…</p>}
            {removing && attention.isError && (
              <p role="alert">
                Delivery status could not be checked. Close this dialog and try again.
              </p>
            )}
            {blockedByUncertainSend && (
              <p role="alert">
                {uncertainSends === 1
                  ? "One message may or may not have been sent."
                  : `${uncertainSends} messages may or may not have been sent.`}{" "}
                Account removal is blocked while delivery is uncertain. Check your Sent mailbox in
                your provider to confirm delivery.
              </p>
            )}
            {needsAcknowledgement && (
              <label className="account-action-acknowledge">
                <input
                  type="checkbox"
                  checked={acknowledged}
                  onChange={(event) => setAcknowledged(event.target.checked)}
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
    <div>
      <p>{removing ? "These will be lost:" : "These stay on this device and wait:"}</p>
      <ul>
        {loss.map((line) => (
          <li key={line}>{line}</li>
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
