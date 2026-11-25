import { queryOptions } from "@tanstack/react-query";
import { describeCommandError } from "../error";
import { mailKeys, pageCachePolicy } from "../mail";
import { commands, type SignalCategory, type SignalSummary } from "../tauri/generated/bindings";
import { readCommand } from "../tauri/result";

export type { SignalCategory, SignalSummary };

export function threadSignalsQuery(accountId: number, threadId: number) {
  return queryOptions({
    queryKey: [...mailKeys.account(accountId), "signals", threadId],
    queryFn: () =>
      readCommand(commands.threadSignals({ accountId, threadId }), describeCommandError),
    ...pageCachePolicy,
  });
}

export function signalsOfCategory(
  signals: readonly SignalSummary[] | undefined,
  category: SignalCategory,
): SignalSummary[] {
  return (signals ?? []).filter((signal) => signal.kind === category);
}
