import { Tooltip, TooltipContent, TooltipTrigger } from "@hotkey/ui";
import { CloudOffIcon, ErrorIcon, GoogleIcon, RefreshCwIcon } from "@hotkey/ui/icons";
import { useQuery } from "@tanstack/react-query";
import type { ComponentType } from "react";
import { useAccountStatus } from "../../lib/mail";
import {
  describeAccountSync,
  type SyncIndicator,
  type SyncIndicatorState,
  syncSnapshotQuery,
} from "../../lib/sync";
import { useClock } from "./use-clock";

// Exhaustive so a new state must choose its icon. An account at rest shows its own mark;
// the others replace it with the reason it is not at rest.
const stateIcons: Record<SyncIndicatorState, ComponentType<{ size?: number }>> = {
  idle: GoogleIcon,
  working: RefreshCwIcon,
  offline: CloudOffIcon,
  error: ErrorIcon,
};

/** The account's synchronization as words, kept current with the status Rust pushes. */
export function useAccountSyncIndicator(accountId: number): SyncIndicator {
  const status = useAccountStatus();
  const snapshot = useQuery(syncSnapshotQuery(accountId));
  const now = useClock();
  const account = status.data?.accounts.find((item) => item.id === accountId);
  return describeAccountSync(account, snapshot.data, now, status.isError);
}

/**
 * The account's icon: its Google mark at rest, a spinner while it syncs, a cloud with a line
 * through it when offline, an error mark when it needs attention. Hovering it explains the
 * state. Assistive technology reads the short summary beside the icon; with `announce` it also
 * hears it whenever the state changes, which suits a place that is not itself a button.
 */
export function AccountSyncIcon({
  accountId,
  announce = false,
}: {
  accountId: number;
  announce?: boolean;
}) {
  const indicator = useAccountSyncIndicator(accountId);
  const Icon = stateIcons[indicator.state];
  return (
    <>
      <Tooltip>
        <TooltipTrigger
          render={<span className="account-sync" data-state={indicator.state} aria-hidden="true" />}
        >
          <Icon size={15} />
        </TooltipTrigger>
        <TooltipContent side="right">{indicator.label}</TooltipContent>
      </Tooltip>
      <span className="sr-only" role={announce ? "status" : undefined}>
        {indicator.summary}
      </span>
    </>
  );
}
