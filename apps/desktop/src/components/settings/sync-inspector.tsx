import { Button } from "@hotkey/ui";
import { useQuery } from "@tanstack/react-query";
import { describeError } from "../../lib/error";
import { syncSnapshotQuery } from "../../lib/sync";
import type { AccountStatus } from "../../lib/tauri/generated/bindings";
import { useAccountStatus } from "../accounts/hooks/use-account-status";
import { useRequestMailSync } from "./hooks/use-request-mail-sync";

export function SyncInspector() {
  const status = useAccountStatus();
  const sync = useRequestMailSync();
  const snapshot = status.data;

  return (
    <section className="settings-group" aria-label="Live sync snapshot">
      <h3>Live sync snapshot</h3>
      <div className="setting-row">
        <div>
          {snapshot && <strong>Snapshot revision {snapshot.revision}</strong>}
          {status.isPending && <p role="status">Reading worker state…</p>}
          {status.isError && <p role="alert">{describeError(status.error)}</p>}
          {snapshot?.accounts.length === 0 && <p>No accounts registered.</p>}
          {sync.isSuccess && <p role="status">Sync requested for all running workers.</p>}
          {sync.isError && <p role="alert">{describeError(sync.error)}</p>}
        </div>
        <Button
          variant="outline"
          size="sm"
          disabled={sync.isPending || !snapshot?.accounts.length}
          onClick={() => sync.mutate()}
        >
          {sync.isPending ? "Requesting…" : "Sync now"}
        </Button>
      </div>
      {snapshot?.accounts.map((account) => (
        <AccountSyncSnapshot key={account.id} account={account} />
      ))}
    </section>
  );
}

const LANES = [
  ["foreground", "Foreground"],
  ["incremental", "Incremental"],
  ["backfill", "Backfill"],
] as const;

function describeLane(lane: {
  requests: number;
  estimatedQuotaUnits: number;
  budgetWaitMs: number;
}): string {
  return `${lane.requests} / ${lane.estimatedQuotaUnits} / ${lane.budgetWaitMs}`;
}

function AccountSyncSnapshot({ account }: { account: AccountStatus }) {
  const snapshot = useQuery({ ...syncSnapshotQuery(account.id), refetchInterval: 2_000 });
  const metrics = snapshot.data?.requestMetrics;
  const fields = [
    ["Authentication", account.authentication],
    ["Connection", account.connection],
    ["Notification channel", snapshot.data?.notificationChannel ?? "No worker"],
    ["Worker activity", account.syncActivity ?? "None reported"],
    ["Sync failed", String(account.syncFailed)],
    ...(metrics
      ? [
          ["HTTP requests", String(metrics.requests)],
          ["Estimated quota units", String(metrics.estimatedQuotaUnits)],
          ["Rate-limit responses", String(metrics.throttled)],
          ["Backoff elapsed (ms)", String(metrics.backoffMs)],
          ["Budget wait (ms)", String(metrics.budgetWaitMs)],
          ...LANES.map(([lane, label]): [string, string] => [
            `${label} lane: requests / units / budget wait (ms)`,
            describeLane(metrics.lanes[lane]),
          ]),
          [
            "Latency p50 / p95 upper bounds (ms)",
            `${metrics.latencyP50Ms} / ${metrics.latencyP95Ms}`,
          ],
        ]
      : []),
  ];

  return (
    <div className="sync-inspector-account">
      <h4>Account {account.id}</h4>
      {snapshot.isError && <p role="alert">{describeError(snapshot.error)}</p>}
      <dl>
        {fields.map(([label, value]) => (
          <div className="sync-inspector-field" key={label}>
            <dt>{label}</dt>
            <dd>
              <code>{value}</code>
            </dd>
          </div>
        ))}
      </dl>
    </div>
  );
}
