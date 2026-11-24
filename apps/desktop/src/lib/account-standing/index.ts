import { attentionCount } from "../attention";
import type { SyncIndicator } from "../sync";
import type { AccountAttention, AccountStatus, StorageIssue } from "../tauri/generated/bindings";

/**
 * How one account is doing, in the words the footer, the account list and Settings share so
 * they never disagree. The state comes from what Rust pushed; this only classifies it.
 */
export type Standing = "attention" | "syncing" | "offline" | "disconnected" | "synced";

export type AccountStanding = {
  accountId: number;
  standing: Standing;
  /** One sentence with the detail, for a tooltip. */
  phrase: string;
  /** A few words, for the line under an account's name. */
  summary: string;
};

/**
 * The account's standing. Anything waiting on the person outranks the rest: a refused send or
 * organizing change, a sign-in Google rejected, a failed sync, or mail that cannot be opened. A
 * disconnection the person chose is not a problem, so it only has its own gray state.
 */
export function standingOf(
  status: AccountStatus | undefined,
  indicator: SyncIndicator,
  attention: AccountAttention | undefined,
  storageIssue: StorageIssue | null,
): Standing {
  if (storageIssue !== null || (attention !== undefined && attentionCount(attention) > 0)) {
    return "attention";
  }
  if (status?.authentication === "disconnected") {
    return "disconnected";
  }
  switch (indicator.state) {
    case "error":
      return "attention";
    case "working":
      return "syncing";
    case "offline":
      return "offline";
    case "idle":
      return "synced";
  }
}

/** The tooltip sentence for a standing, using the sync indicator's detail where it has one. */
export function standingPhrase(
  standing: Standing,
  indicator: SyncIndicator,
  attention: AccountAttention | undefined,
  storageIssue: StorageIssue | null,
): string {
  if (storageIssue !== null) {
    return "This account's mail cannot be opened. Open Accounts settings.";
  }
  if (standing === "attention" && attention !== undefined && attentionCount(attention) > 0) {
    const count = attentionCount(attention);
    return count === 1 ? "1 item needs your attention" : `${count} items need your attention`;
  }
  return indicator.label;
}

/** The few words that say how an account is doing, such as "Up to date" or "2 items need you". */
export function standingSummary(
  standing: Standing,
  indicator: SyncIndicator,
  attention: AccountAttention | undefined,
  storageIssue: StorageIssue | null,
): string {
  if (storageIssue !== null) {
    return "Mail can't be opened";
  }
  if (standing === "attention" && attention !== undefined && attentionCount(attention) > 0) {
    const count = attentionCount(attention);
    return count === 1 ? "1 item needs you" : `${count} items need you`;
  }
  return indicator.summary;
}

export type FooterSummary = {
  text: string;
  tone: "normal" | "attention";
  /** Whether the line describes work in progress, so it pulses. */
  active: boolean;
};

function accountsCount(count: number): string {
  return count === 1 ? "1 account" : `${count} accounts`;
}

/**
 * The sidebar's status line. One account reads in its own words, such as "Up to date". Several
 * accounts are counted, most urgent first: needing attention, syncing, offline, then connected.
 * An account the person disconnected never raises the line to a warning.
 */
export function summarizeStandings(standings: readonly AccountStanding[]): FooterSummary {
  const [only] = standings;
  if (standings.length === 1 && only) {
    return {
      text: only.summary,
      tone: only.standing === "attention" ? "attention" : "normal",
      active: only.standing === "syncing",
    };
  }
  const count = (wanted: Standing) => standings.filter((item) => item.standing === wanted).length;
  const attention = count("attention");
  if (attention > 0) {
    const verb = attention === 1 ? "needs" : "need";
    return {
      text: `${accountsCount(attention)} ${verb} attention`,
      tone: "attention",
      active: false,
    };
  }
  const syncing = count("syncing");
  if (syncing > 0) {
    return { text: `${accountsCount(syncing)} syncing`, tone: "normal", active: true };
  }
  const offline = count("offline");
  if (offline > 0) {
    return { text: `${accountsCount(offline)} offline`, tone: "normal", active: false };
  }
  const connected = count("synced");
  return {
    text: connected > 0 ? `${accountsCount(connected)} connected` : "No accounts connected",
    tone: "normal",
    active: false,
  };
}
