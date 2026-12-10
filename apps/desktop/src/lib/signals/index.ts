import { queryOptions } from "@tanstack/react-query";
import { describeCommandError, describeIntegrationError } from "../error";
import { mailKeys, pageCachePolicy } from "../mail";
import { detectedDateReminder } from "../reminders";
import type { PaletteSuggestion } from "../shortcuts/palette";
import {
  commands,
  type LinkSummary,
  type SignalCategory,
  type SignalSummary,
} from "../tauri/generated/bindings";
import { readCommand } from "../tauri/result";
import { hostOf } from "../url";

export type { LinkSummary, SignalCategory, SignalSummary };

const LINK_CONFIDENCE = 70;

export type LinkSuggestion = PaletteSuggestion & { url: string };

export function threadLinkQuery(accountId: number, threadId: number) {
  return queryOptions({
    queryKey: [...mailKeys.account(accountId), "link", threadId],
    queryFn: () => readCommand(commands.threadLink({ accountId, threadId }), describeCommandError),
    ...pageCachePolicy,
  });
}

export function linkSuggestion(link: LinkSummary | null | undefined): LinkSuggestion | undefined {
  if (!link) {
    return undefined;
  }
  const host = hostOf(link.url);
  return {
    id: `open-link:${link.url}`,
    title: `Open link to ${host}`,
    evidence: link.label ?? host,
    icon: "link",
    confidence: LINK_CONFIDENCE,
    keywords: ["open", "link", "browser", link.label ?? ""],
    url: link.url,
  };
}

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

export type MeetingSuggestion = PaletteSuggestion & { url: string };

export function meetingSuggestions(
  signals: readonly SignalSummary[] | undefined,
): MeetingSuggestion[] {
  return signalsOfCategory(signals, "meetingLink")
    .slice(0, 1)
    .map((signal) => ({
      id: `meeting-link:${signal.value}`,
      title: "Join meeting",
      evidence: signal.evidence,
      icon: "meeting",
      confidence: signal.confidence,
      keywords: ["join", "meeting", "call", "video", "zoom", "meet", "teams", "webex"],
      url: signal.value,
    }));
}

export async function openDetectedLink(url: string): Promise<string> {
  await readCommand(commands.openLink(url), describeIntegrationError);
  return "Opened the link in your browser";
}

export async function joinMeeting(url: string): Promise<string> {
  await readCommand(commands.openLink(url), describeIntegrationError);
  return "Opened the meeting in your browser";
}

const MAX_DATE_SUGGESTIONS = 2;

export type DateSuggestion = PaletteSuggestion & { at: Date };

export function dateSuggestions(
  signals: readonly SignalSummary[] | undefined,
  receivedAt: Date,
  now: Date,
): DateSuggestion[] {
  const sameYear = (at: Date) => at.getFullYear() === now.getFullYear();
  return signalsOfCategory(signals, "date")
    .flatMap((signal) => {
      const at = detectedDateReminder(signal.value, receivedAt, now);
      return at ? [{ signal, at }] : [];
    })
    .sort((first, second) => first.at.getTime() - second.at.getTime())
    .filter(
      (resolved, index, all) =>
        all.findIndex((other) => other.at.getTime() === resolved.at.getTime()) === index,
    )
    .slice(0, MAX_DATE_SUGGESTIONS)
    .map(({ signal, at }) => ({
      id: `date:${signal.value}`,
      title: `Remind me on ${new Intl.DateTimeFormat(undefined, {
        weekday: "short",
        month: "short",
        day: "numeric",
        ...(sameYear(at) ? {} : { year: "numeric" }),
      }).format(at)}`,
      evidence: signal.evidence,
      icon: "reminder",
      confidence: signal.confidence,
      keywords: ["remind", "reminder", "date", "snooze", signal.evidence],
      at,
    }));
}
