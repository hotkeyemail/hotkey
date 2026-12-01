import type { RelaySnapshot } from "../../../lib/tauri/generated/bindings";

export function relayStatusText(snapshot: RelaySnapshot): string {
  switch (snapshot.availability.kind) {
    case "notConfigured":
      return "This build has no relay, so Hotkey checks for new mail on a schedule.";
    case "off":
      return "Off. Hotkey checks for new mail on a schedule.";
    case "on":
      return describeAccounts(snapshot.accounts);
  }
}

function describeAccounts(accounts: RelaySnapshot["accounts"]): string {
  const served = accounts.filter((account) => account.state.kind !== "unavailable");
  if (served.length === 0) {
    return accounts.length === 0
      ? "No accounts are connected yet."
      : "Push isn't available for your accounts, so Hotkey checks for new mail on a schedule.";
  }
  const connected = served.filter((account) => account.state.kind === "connected").length;
  const noun = served.length === 1 ? "account" : "accounts";
  const base = `Connected for ${connected} of ${served.length} ${noun}.`;
  return connected === served.length
    ? base
    : `${base} The others are reconnecting and are checked on a schedule meanwhile.`;
}
