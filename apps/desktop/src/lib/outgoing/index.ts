import {
  type MutationOptions,
  type QueryClient,
  queryOptions,
  useMutation,
  useQueryClient,
} from "@tanstack/react-query";
import { reloadDrafts } from "../drafts";
import { DesktopTransportError, describeCommandError, describeError } from "../error";
import { mailKeys } from "../mail";
import {
  commands,
  type Draft_Serialize,
  type OutgoingMessage,
  type OutgoingStatus,
  type ReplyMode,
  type RestoredDraft_Serialize,
} from "../tauri/generated/bindings";
import { readCommand } from "../tauri/result";

/**
 * Snapshots of Rust's outgoing queue and the commands that change it.
 *
 * Rust owns delivery: a queued message is stored locally and sent when its undo window
 * ends. The frontend shows what Rust reports and never predicts a delivery outcome.
 */

function outgoingKey(accountId: number) {
  return [...mailKeys.account(accountId), "outgoing"];
}

/** Everything unsent for the account, then recently sent mail, newest first. */
export function outgoingQuery(accountId: number) {
  return queryOptions({
    queryKey: outgoingKey(accountId),
    queryFn: () => readCommand(commands.outgoingMessages(accountId), describeCommandError),
  });
}

/** Outgoing commands share one scope, so their effects reach Rust in the order they were made. */
const outgoingMutationScope = { id: "outgoing-message" };

/**
 * Re-reads the queue and the drafts after every outgoing command, also after a failure:
 * a transport failure may follow a command Rust already recorded. A message moves
 * between the drafts and the queue, so both lists can change.
 */
async function reloadOutgoing(queryClient: QueryClient, accountId: number): Promise<void> {
  await Promise.all([
    queryClient.invalidateQueries({ queryKey: outgoingKey(accountId) }),
    queryClient.invalidateQueries({ queryKey: mailKeys.attention }),
    reloadDrafts(queryClient, accountId),
  ]);
}

type SendRequest = { accountId: number; draftId: string };

/** Queues a stored draft behind Rust's default undo window; it leaves the drafts. */
export function sendDraftMutation(
  queryClient: QueryClient,
): MutationOptions<OutgoingMessage, Error, SendRequest> {
  return {
    mutationFn: ({ accountId, draftId }) =>
      // `null` asks for the engine's default undo window.
      readCommand(commands.sendDraft(accountId, draftId), describeCommandError),
    scope: outgoingMutationScope,
    onSettled: (_queued, _error, { accountId }) => reloadOutgoing(queryClient, accountId),
  };
}

export function useSendDraft() {
  const queryClient = useQueryClient();
  return useMutation(sendDraftMutation(queryClient));
}

/**
 * Rust's starting draft for a reply, reply-all or forward: recipients, subject and
 * threading filled in. Nothing is stored until the composer saves it. Not cached,
 * because it is only ever read to open the composer.
 */
export function draftReply(
  accountId: number,
  messageId: number,
  mode: ReplyMode,
): Promise<Draft_Serialize> {
  return readCommand(commands.draftReply(accountId, messageId, mode), describeCommandError);
}

/** Both put the message back among the stored drafts, and name the draft to reopen. */
export type TakeBackAction = "undo" | "discard";

export type TakeBackRequest = { accountId: number; outgoingId: string; action: TakeBackAction };

export function takeBackMutation(
  queryClient: QueryClient,
): MutationOptions<RestoredDraft_Serialize, Error, TakeBackRequest> {
  return {
    mutationFn: ({ accountId, outgoingId, action }) => {
      const request =
        action === "undo"
          ? commands.undoSend(accountId, outgoingId)
          : commands.discardOutgoing(accountId, outgoingId);
      return readCommand(request, describeCommandError);
    },
    scope: outgoingMutationScope,
    onSettled: (_draft, _error, { accountId }) => reloadOutgoing(queryClient, accountId),
  };
}

export function useTakeBack() {
  const queryClient = useQueryClient();
  return useMutation(takeBackMutation(queryClient));
}

/** The person's decisions about a failed or uncertain message that keep it in the queue. */
export type SettleAction = "sendAgain" | "markSent";

export type SettleRequest = { accountId: number; outgoingId: string; action: SettleAction };

export function settleMutation(
  queryClient: QueryClient,
): MutationOptions<null, Error, SettleRequest> {
  return {
    mutationFn: ({ accountId, outgoingId, action }) => {
      const request =
        action === "sendAgain"
          ? commands.sendAgain(accountId, outgoingId)
          : commands.markSent(accountId, outgoingId);
      return readCommand(request, describeCommandError);
    },
    scope: outgoingMutationScope,
    onSettled: (_result, _error, { accountId }) => reloadOutgoing(queryClient, accountId),
  };
}

export function useSettle() {
  const queryClient = useQueryClient();
  return useMutation(settleMutation(queryClient));
}

/**
 * A safe explanation of an outgoing failure. When the transport failed, Rust may still
 * have queued, cancelled or sent the message, so the person is sent to the queue rather
 * than told to repeat the action.
 */
export function describeOutgoingError(error: unknown): string {
  if (error instanceof DesktopTransportError) {
    return "Hotkey could not confirm what happened to this message. Check your Sent mailbox in your provider before trying again.";
  }
  return describeError(error);
}

export const outgoingStatusLabels = {
  scheduled: "Queued to send",
  sending: "Sending",
  sent: "Sent",
  failed: "Not sent",
  uncertain: "Delivery unconfirmed",
} satisfies Record<OutgoingStatus, string>;

/** What the person needs to know to choose; null where the label says everything. */
export const outgoingStatusExplanations = {
  scheduled: null,
  sending: null,
  sent: null,
  failed: "The provider refused this message, so nothing was sent.",
  uncertain:
    "This message may or may not have been sent. Check your Sent mail before choosing: sending it again may deliver a duplicate.",
} satisfies Record<OutgoingStatus, string | null>;

/**
 * Whole seconds left until `sendAfter` (Unix milliseconds from Rust), rounded up so a
 * countdown never shows zero while undo is still possible. Never negative.
 */
export function secondsUntilSend(sendAfter: string, now: number): number {
  const deadline = Number(sendAfter);
  if (!Number.isFinite(deadline)) {
    return 0;
  }
  return Math.max(0, Math.ceil((deadline - now) / 1000));
}

/** Keep undo available, then allow eight seconds for delivery feedback, even offline. */
export function sendNoticeMilliseconds(sendAfter: string, now: number): number {
  return Math.min(secondsUntilSend(sendAfter, now) * 1000, 60000) + 8000;
}
