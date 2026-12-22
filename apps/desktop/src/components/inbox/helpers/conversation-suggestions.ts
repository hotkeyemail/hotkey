import type { QueryObserverOptions } from "@tanstack/react-query";
import {
  type AttachmentRequest,
  attachmentSuggestions,
  messageAttachmentsQuery,
} from "../../../lib/attachments";
import {
  calendarSuggestion,
  openInvite,
  type RsvpAnswer,
  rsvpSuggestions,
  sendRsvp,
  threadInviteQuery,
} from "../../../lib/calendar";
import { type ListEntry, threadKey } from "../../../lib/conversations";
import { describeError } from "../../../lib/error";
import { analyzeThreadQuery, openIntentLink, threadIntentQuery } from "../../../lib/intelligence";
import { modelRows } from "../../../lib/intelligence/boost";
import type { ActionBoosts } from "../../../lib/shortcuts/palette";
import type { RegisteredSuggestion } from "../../../lib/shortcuts/suggestions";
import {
  codeSuggestions,
  copyCode,
  dateSuggestions,
  joinMeeting,
  meetingSuggestions,
  threadSignalsQuery,
} from "../../../lib/signals";
import type {
  AttachmentSummary,
  IntentResult_Serialize,
  InviteSummary,
  OutgoingMessage,
  SignalSummary,
  ThreadRequest,
  UnsubscribeKind,
} from "../../../lib/tauri/generated/bindings";
import {
  threadUnsubscribeQuery,
  unsubscribe,
  unsubscribeSuggestion,
} from "../../../lib/unsubscribe";
import { type ConversationAction, remindAction } from "./conversation-actions";
import { senderSearchSuggestion } from "./sender-search";

/** What the engine found in a conversation. A fact not read yet is undefined. */
export type ConversationFacts = {
  signals: readonly SignalSummary[] | undefined;
  unsubscribe: UnsubscribeKind | null | undefined;
  invite: InviteSummary | null | undefined;
  intent: IntentResult_Serialize | undefined;
  attachments: readonly AttachmentSummary[] | undefined;
};

export type QueuedSend = {
  accountId: number;
  queued: OutgoingMessage;
  /** Its toast takes the place of the last send's, instead of joining it. */
  replacesEarlier: boolean;
};

/** The Inbox behind the palette, and the actions it owns. */
export type SuggestionScreen = {
  /** The conversations an action would change now. */
  targets: readonly ListEntry[];
  /** Runs a conversation action, which reports its own failure and offers Undo. */
  run: (action: ConversationAction) => Promise<boolean>;
  /** Searches the current view. */
  search: (text: string) => void;
  /** Shows a queued message with its Undo. */
  showQueuedSend: (send: QueuedSend) => void;
  openFile: (request: AttachmentRequest) => Promise<unknown>;
  downloadFile: (request: AttachmentRequest) => Promise<unknown>;
};

export type ConversationSuggestions = {
  suggestions: RegisteredSuggestion[];
  /** How far the model raises commands for this conversation. */
  actionBoosts: ActionBoosts;
  /** The model is still reading the message, so more may appear. */
  reading: boolean;
};

/**
 * The one conversation suggestions apply to: the cursor's, or the only listed one of a persistent
 * selection. Nothing when there is none or there are several.
 */
function onlyConversation(targets: readonly ListEntry[]): ListEntry | undefined {
  return targets.length === 1 ? targets[0] : undefined;
}

/** The conversations suggestions are described for, and what was true of them. */
export type SuggestionChoice = {
  targets: readonly ListEntry[];
  /** Remind me is available for them. */
  canRemind: boolean;
};

/** What a screen starts with, so one that appears behind an open palette offers nothing. */
export const nothingChosen: SuggestionChoice = { targets: [], canRemind: false };

/**
 * The choice suggestions follow. While the palette is open it stays with the conversations chosen
 * when it opened, so no other conversation's rows take their place. `previous` is the choice last
 * rendered: the first open render may already carry new mail, and the palette still shows that one.
 */
export function choiceForPalette(
  previous: SuggestionChoice,
  current: SuggestionChoice,
  paletteOpen: boolean,
): SuggestionChoice {
  const unchanged =
    previous.canRemind === current.canRemind &&
    sameTargets(previous, current, (before, after) => before === after);
  if (unchanged) {
    return previous;
  }
  const moved = !sameTargets(previous, current, (before, after) => before.key === after.key);
  return paletteOpen && moved ? previous : current;
}

function sameTargets(
  previous: SuggestionChoice,
  current: SuggestionChoice,
  same: (before: ListEntry, after: ListEntry) => boolean,
): boolean {
  return (
    previous.targets.length === current.targets.length &&
    previous.targets.every((before, index) => {
      const after = current.targets[index];
      return after !== undefined && same(before, after);
    })
  );
}

type FactQuery<Fact> = QueryObserverOptions<Fact, Error, Fact, Fact, (string | number)[]>;

export type ConversationFactQueries = {
  signals: FactQuery<SignalSummary[]>;
  unsubscribe: FactQuery<UnsubscribeKind | null>;
  invite: FactQuery<InviteSummary | null>;
  intent: FactQuery<IntentResult_Serialize>;
  attachments: FactQuery<AttachmentSummary[]>;
  /** Asks the model to read the message. The intent is where its answer appears. */
  analysis: QueryObserverOptions<boolean, Error, boolean, boolean, (string | number | boolean)[]>;
};

/** The facts to read for the chosen conversations. All are disabled unless suggestions apply. */
export function conversationFactQueries(targets: readonly ListEntry[]): ConversationFactQueries {
  const conversation = onlyConversation(targets);
  const accountId = conversation?.accountId ?? 0;
  const threadId = conversation?.message.threadId ?? 0;
  const messageId = conversation?.message.id ?? 0;
  const enabled = conversation !== undefined;
  const bodyComplete = conversation?.message.bodyComplete === true;
  return {
    signals: { ...threadSignalsQuery(accountId, threadId), enabled },
    unsubscribe: { ...threadUnsubscribeQuery(accountId, threadId), enabled },
    invite: { ...threadInviteQuery(accountId, threadId), enabled },
    intent: { ...threadIntentQuery(accountId, threadId, messageId), enabled },
    attachments: { ...messageAttachmentsQuery(accountId, messageId), enabled: bodyComplete },
    analysis: {
      ...analyzeThreadQuery(accountId, threadId, messageId, bodyComplete),
      enabled: bodyComplete,
    },
  };
}

/** Describes what the palette offers for the chosen conversations, ready to run. */
export function describeConversationSuggestions({
  targets,
  facts,
  canRemind,
  now,
  screen,
}: {
  targets: readonly ListEntry[];
  facts: ConversationFacts;
  /** Remind me is available for the conversation. */
  canRemind: boolean;
  now: () => Date;
  /** The screen now. Its targets can have moved on from the ones described. */
  screen: SuggestionScreen;
}): ConversationSuggestions {
  const conversation = onlyConversation(targets);
  if (conversation === undefined) {
    return { suggestions: [], actionBoosts: {}, reading: false };
  }
  const { accountId, message } = conversation;
  const thread: ThreadRequest = { accountId, threadId: message.threadId };
  const { openLink, codeBoost, actionBoosts } = modelRows(facts.intent?.intent);
  const invitation = calendarSuggestion(facts.invite);
  const unsubscribeRow = unsubscribeSuggestion(facts.unsubscribe);
  const senderSearch = senderSearchSuggestion(message.sender);
  const dates = canRemind
    ? dateSuggestions(facts.signals, new Date(Number(message.receivedAt)), now())
    : [];

  const suggestions: RegisteredSuggestion[] = codeSuggestions(facts.signals).map((code) => ({
    ...code,
    ...(codeBoost?.value === code.value ? { boost: codeBoost.boost } : {}),
    run: () => orFailure(() => copyCode(code.value)),
  }));
  if (openLink) {
    suggestions.push({ ...openLink, run: () => orFailure(() => openIntentLink(openLink.url)) });
  }
  for (const meeting of meetingSuggestions(facts.signals)) {
    suggestions.push({ ...meeting, run: () => orFailure(() => joinMeeting(meeting.url)) });
  }
  if (unsubscribeRow) {
    suggestions.push({ ...unsubscribeRow, run: () => runUnsubscribe(screen, thread) });
  }
  if (invitation) {
    suggestions.push({
      ...invitation,
      run: () => orFailure(() => openInvite(accountId, invitation.attachmentId)),
    });
  }
  for (const rsvp of rsvpSuggestions(facts.invite)) {
    suggestions.push({ ...rsvp, run: () => answerInvitation(screen, thread, rsvp.answer) });
  }
  for (const date of dates) {
    suggestions.push({
      ...date,
      run: async () => {
        if (date.at <= now()) {
          return "That time has already passed";
        }
        const { targets: current, run } = screen;
        if (onlyConversation(current)?.key !== conversation.key) {
          return "Select the conversation again to set that reminder";
        }
        await run(remindAction(conversation, date.at));
        return "";
      },
    });
  }
  for (const file of attachmentSuggestions(facts.attachments)) {
    const request = { accountId, attachmentId: file.attachmentId };
    suggestions.push({
      ...file,
      run: () =>
        orFailure(async () => {
          if (file.action === "open") {
            await screen.openFile(request);
            return "";
          }
          await screen.downloadFile(request);
          return `Downloaded ${file.fileName}`;
        }),
    });
  }
  if (senderSearch) {
    suggestions.push({
      ...senderSearch,
      run: async () => {
        screen.search(senderSearch.query);
        return "";
      },
    });
  }
  return {
    // The palette chooses by id, so a row left from another conversation must match nothing.
    suggestions: suggestions.map((suggestion) => ({
      ...suggestion,
      id: `${conversation.key}:${suggestion.id}`,
    })),
    actionBoosts,
    reading: facts.intent?.pending === true,
  };
}

/** What a request tells the person, or why it failed. */
async function orFailure(request: () => Promise<string>): Promise<string> {
  try {
    return await request();
  } catch (error) {
    return describeError(error);
  }
}

function runUnsubscribe(screen: SuggestionScreen, thread: ThreadRequest): Promise<string> {
  return orFailure(async () => {
    const { notice, queued } = await unsubscribe(thread.accountId, thread.threadId);
    if (queued) {
      screen.showQueuedSend({ accountId: thread.accountId, queued, replacesEarlier: false });
    }
    return notice;
  });
}

/**
 * The conversations whose invitation is being answered. Kept outside the described suggestions,
 * which are replaced while an answer is on its way.
 */
const answering = new Set<string>();

/** Sends one answer at a time for a conversation; another one meanwhile is ignored. */
async function answerInvitation(
  screen: SuggestionScreen,
  { accountId, threadId }: ThreadRequest,
  answer: RsvpAnswer,
): Promise<string> {
  const key = threadKey(accountId, threadId);
  if (answering.has(key)) {
    return "";
  }
  answering.add(key);
  try {
    return await orFailure(async () => {
      const queued = await sendRsvp(accountId, threadId, answer);
      screen.showQueuedSend({ accountId, queued, replacesEarlier: true });
      return "";
    });
  } finally {
    answering.delete(key);
  }
}
