import { Button } from "@hotkey/ui";
import { RefreshCwIcon as RefreshCw } from "@hotkey/ui/icons";
import { useQuery } from "@tanstack/react-query";
import { useEffect, useState } from "react";
import { describeError } from "../lib/error";
import { useAccountStatus } from "../lib/mail";
import {
  describeFirstSync,
  describeSync,
  isFirstSync,
  syncSnapshotQuery,
  useSetDownloadsPaused,
  useSyncNow,
} from "../lib/sync";

/** How often "5 min ago" is redrawn. */
const CLOCK_TICK_MILLISECONDS = 30_000;

function useClock(): number {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now()), CLOCK_TICK_MILLISECONDS);
    return () => clearInterval(timer);
  }, []);
  return now;
}

/**
 * Where the viewed account's synchronization stands, with a check-now button and, while
 * mail is still downloading, a pause/resume control and the first-download progress.
 * Everything shown is Rust's answer; the buttons only send requests.
 */
export function SyncStatus({ accountId }: { accountId: number | null }) {
  const status = useAccountStatus();
  const account = status.data?.accounts.find((item) => item.id === accountId);
  const snapshot = useQuery({ ...syncSnapshotQuery(accountId ?? 0), enabled: accountId !== null });
  const syncNow = useSyncNow();
  const setPaused = useSetDownloadsPaused();
  const now = useClock();
  if (accountId === null || !account) {
    return null;
  }

  const description = describeSync(account, snapshot.data, now);
  const firstSync = isFirstSync(account, snapshot.data);
  const downloading = firstSync || account.syncActivity === "downloadingOlderMail";
  const paused = snapshot.data?.downloadsPaused ?? false;
  const canSync = account.authentication === "authenticated" && !account.syncFailed;
  const failure = syncNow.error ?? setPaused.error;

  return (
    <div className="sync-status" data-phase={description.phase}>
      {firstSync && snapshot.data && (
        <div className="sync-banner" role="status">
          <strong>Setting up your mailbox</strong>
          <span>{describeFirstSync(snapshot.data)}</span>
          <span className="sync-banner-note">
            Recent mail comes first. Older mail follows in the background.
          </span>
        </div>
      )}
      <div className="sync-line">
        <span className="sync-label" role="status">
          {description.label}
        </span>
        {canSync && (
          <Button
            variant="ghost"
            size="icon-sm"
            aria-label="Check for new mail now"
            title="Check for new mail now"
            disabled={syncNow.isPending}
            onClick={() => syncNow.mutate(accountId)}
          >
            <RefreshCw size={13} />
          </Button>
        )}
      </div>
      {canSync && (downloading || paused) && (
        <Button
          variant="ghost"
          size="xs"
          className="sync-pause"
          disabled={setPaused.isPending}
          onClick={() => setPaused.mutate({ accountId, paused: !paused })}
        >
          {paused ? "Resume downloading" : "Pause downloading"}
        </Button>
      )}
      {failure && <p role="alert">{describeError(failure)}</p>}
    </div>
  );
}
