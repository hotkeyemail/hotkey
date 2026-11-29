import { queryOptions } from "@tanstack/react-query";
import { describeCommandError, describeIntegrationError } from "../error";
import { mailKeys, pageCachePolicy } from "../mail";
import type { PaletteSuggestion } from "../shortcuts/palette";
import {
  commands,
  type OutgoingMessage,
  type UnsubscribeKind,
  type UnsubscribeOutcome,
} from "../tauri/generated/bindings";
import { readCommand } from "../tauri/result";

export type { UnsubscribeKind, UnsubscribeOutcome };

const UNSUBSCRIBE_CONFIDENCE = 30;

const OFFER_EVIDENCE: Record<UnsubscribeKind, string> = {
  oneClick: "Asks the sender to remove you",
  mailto: "Emails a removal request, with undo",
  link: "Opens the sender's unsubscribe page",
};

export function threadUnsubscribeQuery(accountId: number, threadId: number) {
  return queryOptions({
    queryKey: [...mailKeys.account(accountId), "unsubscribe", threadId],
    queryFn: () =>
      readCommand(commands.threadUnsubscribe({ accountId, threadId }), describeCommandError),
    ...pageCachePolicy,
  });
}

export function unsubscribeSuggestion(
  kind: UnsubscribeKind | null | undefined,
): PaletteSuggestion | undefined {
  if (!kind) {
    return undefined;
  }
  return {
    id: "unsubscribe",
    title: "Unsubscribe",
    evidence: OFFER_EVIDENCE[kind],
    icon: "unsubscribe",
    confidence: UNSUBSCRIBE_CONFIDENCE,
    keywords: ["unsubscribe", "newsletter", "mailing list", "stop emails", "opt out"],
  };
}

export type UnsubscribeResult = { notice: string; queued?: OutgoingMessage };

export async function unsubscribe(accountId: number, threadId: number): Promise<UnsubscribeResult> {
  const outcome = await readCommand(
    commands.unsubscribe({ accountId, threadId }),
    describeCommandError,
  );
  switch (outcome.kind) {
    case "unsubscribed":
      return { notice: "Unsubscribed. The sender accepted the request." };
    case "rejected":
      return { notice: "The sender did not accept the request." };
    case "refused":
      return { notice: "Hotkey will not contact that address." };
    case "unreachable":
      return { notice: "The sender could not be reached. Try again." };
    case "notOffered":
      return { notice: "This message has no unsubscribe option." };
    case "openLink":
      await readCommand(commands.openLink(outcome.url), describeIntegrationError);
      return { notice: "Opened the sender's unsubscribe page." };
    case "mailQueued":
      return { notice: "", queued: outcome.outgoing };
  }
}
