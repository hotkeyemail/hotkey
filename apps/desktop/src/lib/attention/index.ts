import { queryOptions } from "@tanstack/react-query";
import { describeCommandError } from "../error";
import { mailKeys } from "../mail";
import { type AccountAttention, commands } from "../tauri/generated/bindings";
import { readCommand } from "../tauri/result";

/**
 * Work that stopped and waits for the person: organizing changes the provider refused and
 * messages that were refused or may not have been sent. Rust counts it per account; change
 * events refresh it, so the indicator follows retries and sends without polling.
 */
export const attentionQuery = queryOptions({
  queryKey: mailKeys.attention,
  queryFn: () => readCommand(commands.needsAttention(), describeCommandError),
  staleTime: Number.POSITIVE_INFINITY,
});

export function attentionCount(entry: AccountAttention): number {
  return entry.failedOperations + entry.failedMessages + entry.uncertainMessages;
}

export function totalAttention(entries: readonly AccountAttention[]): number {
  return entries.reduce((total, entry) => total + attentionCount(entry), 0);
}

/** What the indicator says, e.g. "2 items need attention". Sends come first: they matter most. */
export function describeAttention(entries: readonly AccountAttention[]): string {
  const total = totalAttention(entries);
  if (total === 0) {
    return "";
  }
  const unsentMessages = entries.reduce(
    (count, entry) => count + entry.failedMessages + entry.uncertainMessages,
    0,
  );
  if (unsentMessages === total) {
    return total === 1 ? "1 message needs attention" : `${total} messages need attention`;
  }
  return total === 1 ? "1 item needs attention" : `${total} items need attention`;
}

/** The account whose problems the indicator opens: the first with any, in account order. */
export function firstAccountNeedingAttention(entries: readonly AccountAttention[]): number | null {
  return entries.find((entry) => attentionCount(entry) > 0)?.accountId ?? null;
}
