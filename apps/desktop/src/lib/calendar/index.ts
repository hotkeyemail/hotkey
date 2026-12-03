import { queryOptions } from "@tanstack/react-query";
import { describeCommandError } from "../error";
import { mailKeys, pageCachePolicy } from "../mail";
import type { PaletteSuggestion } from "../shortcuts/palette";
import {
  commands,
  type InviteSummary,
  type OutgoingMessage,
  type RsvpAnswer,
} from "../tauri/generated/bindings";
import { readCommand } from "../tauri/result";

export type { InviteSummary, RsvpAnswer };

const CALENDAR_SUGGESTION_CONFIDENCE = 65;

export type CalendarSuggestion = PaletteSuggestion & { attachmentId: string };

export function threadInviteQuery(accountId: number, threadId: number) {
  return queryOptions({
    queryKey: [...mailKeys.account(accountId), "invite", threadId],
    queryFn: () =>
      readCommand(commands.threadInvite({ accountId, threadId }), describeCommandError),
    ...pageCachePolicy,
  });
}

export function inviteTimeLabel(invite: InviteSummary, locale?: string): string {
  const startsAt = new Date(Number(invite.startsAt));
  const timeZone = invite.time === "utc" ? undefined : "UTC";
  const date = new Intl.DateTimeFormat(locale, { dateStyle: "medium", timeZone }).format(startsAt);
  if (invite.time === "allDay") {
    return date;
  }
  const time = new Intl.DateTimeFormat(locale, { timeStyle: "short", timeZone }).format(startsAt);
  return `${date}, ${time}`;
}

const RSVP_SUGGESTION_CONFIDENCE = 60;

const rsvpTitles: Record<RsvpAnswer, string> = {
  accept: "Accept invitation",
  tentative: "Tentatively accept invitation",
  decline: "Decline invitation",
};

export type RsvpSuggestion = PaletteSuggestion & { answer: RsvpAnswer };

export function rsvpSuggestions(
  invite: InviteSummary | null | undefined,
  locale?: string,
): RsvpSuggestion[] {
  if (!invite?.canReply) {
    return [];
  }
  const evidence = [invite.summary, inviteTimeLabel(invite, locale)].filter(Boolean).join(", ");
  return (Object.keys(rsvpTitles) as RsvpAnswer[]).map((answer) => ({
    id: `rsvp-${answer}:${invite.attachmentId}`,
    title: rsvpTitles[answer],
    evidence,
    icon: "calendar",
    confidence: RSVP_SUGGESTION_CONFIDENCE,
    keywords: ["rsvp", "invite", "invitation", "reply", "respond", answer, invite.summary],
    answer,
  }));
}

export function sendRsvp(
  accountId: number,
  threadId: number,
  answer: RsvpAnswer,
): Promise<OutgoingMessage> {
  return readCommand(commands.rsvp({ accountId, threadId, answer }), describeCommandError);
}

export function calendarSuggestion(
  invite: InviteSummary | null | undefined,
  locale?: string,
): CalendarSuggestion | undefined {
  if (!invite) {
    return undefined;
  }
  return {
    id: `calendar:${invite.attachmentId}`,
    title: "Add to calendar",
    evidence: [invite.summary, inviteTimeLabel(invite, locale)].filter(Boolean).join(", "),
    icon: "calendar",
    confidence: CALENDAR_SUGGESTION_CONFIDENCE,
    keywords: ["calendar", "invite", "invitation", "event", "ics", invite.summary, invite.location],
    attachmentId: invite.attachmentId,
  };
}

export async function openInvite(accountId: number, attachmentId: string): Promise<string> {
  await readCommand(commands.openAttachment(accountId, attachmentId), describeCommandError);
  return "";
}
