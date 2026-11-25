import { queryOptions } from "@tanstack/react-query";
import { describeCommandError } from "../error";
import { mailKeys, pageCachePolicy } from "../mail";
import type { PaletteSuggestion } from "../shortcuts/palette";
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

const MAX_CODE_SUGGESTIONS = 2;

export type CodeSuggestion = PaletteSuggestion & { value: string };

export function codeSuggestions(signals: readonly SignalSummary[] | undefined): CodeSuggestion[] {
  return signalsOfCategory(signals, "verificationCode")
    .slice(0, MAX_CODE_SUGGESTIONS)
    .map((signal) => ({
      id: `verification-code:${signal.value}`,
      title: `Copy OTP code ${signal.value}`,
      evidence: signal.evidence,
      confidence: signal.confidence,
      keywords: ["code", "verification", "otp", "copy"],
      value: signal.value,
    }));
}

export async function copyCode(value: string): Promise<string> {
  await readCommand(commands.copySensitiveText(value), describeCommandError);
  return "Copied the OTP code";
}
