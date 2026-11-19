import {
  type MutationOptions,
  type QueryClient,
  queryOptions,
  useMutation,
  useQueryClient,
} from "@tanstack/react-query";
import { DesktopRequestError, describeCommandError } from "../error";
import { mailKeys } from "../mail";
import {
  commands,
  type Draft_Deserialize,
  type Draft_Serialize,
  type DraftSummary,
  events,
} from "../tauri/generated/bindings";
import { readCommand, settleCommand } from "../tauri/result";

/**
 * Rust's stored drafts: the snapshot of the list and the commands that change one.
 *
 * Rust owns the drafts, their durability and their sync with the provider. A command
 * that resolves means Rust stored the change on this device; whether the provider has
 * it is a separate fact the list reports as `onProvider`.
 */

function draftsKey(accountId: number) {
  return [...mailKeys.account(accountId), "drafts"];
}

/** The account's stored drafts, most recently edited first. */
export function draftsQuery(accountId: number) {
  return queryOptions({
    queryKey: draftsKey(accountId),
    queryFn: () => readCommand(commands.listDrafts(accountId), describeCommandError),
    // Rust's change events invalidate the account's snapshots, drafts included.
    staleTime: 30_000,
  });
}

/** Re-reads the drafts list, for use after a command that may have changed it. */
export function reloadDrafts(queryClient: QueryClient, accountId: number): Promise<void> {
  return queryClient.invalidateQueries({ queryKey: draftsKey(accountId) });
}

/**
 * Rust no longer holds the draft being saved, because it was sent or discarded in the
 * meantime. What the person wrote is still in the composer, so it can be stored again.
 */
export class DraftGoneError extends DesktopRequestError {}

const DRAFT_GONE_MESSAGE = "This draft was sent or discarded, so it could not be updated.";

/**
 * Stores the draft, creating it when `draftId` is `null`, and returns its ID. Resolves
 * only once Rust has stored it on this device.
 */
export async function saveDraft(
  accountId: number,
  draftId: string | null,
  draft: Draft_Deserialize,
): Promise<string> {
  const result = await settleCommand(commands.saveDraft(accountId, draftId, draft));
  if (result.status === "ok") {
    return result.data;
  }
  if (result.error.kind === "operationUnavailable") {
    throw new DraftGoneError(DRAFT_GONE_MESSAGE);
  }
  throw new DesktopRequestError(describeCommandError(result.error));
}

/** One stored draft, as Rust has it. */
export function getDraft(accountId: number, draftId: string): Promise<Draft_Serialize> {
  return readCommand(commands.getDraft(accountId, draftId), describeCommandError);
}

export type DiscardDraftRequest = { accountId: number; draftId: string };

/** Throws a stored draft away. A draft that is already gone is the outcome wanted. */
async function discardDraft({ accountId, draftId }: DiscardDraftRequest): Promise<void> {
  const result = await settleCommand(commands.discardDraft(accountId, draftId));
  if (result.status === "error" && result.error.kind !== "operationUnavailable") {
    throw new DesktopRequestError(describeCommandError(result.error));
  }
}

export function discardDraftMutation(
  queryClient: QueryClient,
): MutationOptions<void, Error, DiscardDraftRequest> {
  return {
    mutationFn: discardDraft,
    // Also after a failure: the transport may have failed after Rust discarded it.
    onSettled: (_result, _error, { accountId }) => reloadDrafts(queryClient, accountId),
  };
}

export function useDiscardDraft() {
  const queryClient = useQueryClient();
  return useMutation(discardDraftMutation(queryClient));
}

/**
 * Saves the composer's text when the window closes or the app quits.
 *
 * The text is an unacknowledged buffer in the page, so Rust cannot save it itself. While
 * this is registered Rust holds a close or quit, tells the page, and exits only when the
 * page reports `finishQuit`. If `saveUnsavedText` resolves `false` the text could not be
 * stored: the app stays open so the composer can show why, instead of losing it. A page
 * that never answers is abandoned by Rust after a few seconds. Returns the function that
 * stops listening.
 */
export function observeQuitRequests(saveUnsavedText: () => Promise<boolean>): () => void {
  let active = true;
  const subscription = events.quitRequested.listen(async () => {
    let saved = false;
    try {
      saved = await saveUnsavedText();
    } catch {
      saved = false;
    }
    await commands.finishQuit(saved).catch(() => undefined);
  });
  // Rust waits for the page only once it is certain to be listening.
  void subscription
    .then(() => {
      if (active) {
        void commands.setQuitFlushReady(true).catch(() => undefined);
      }
    })
    .catch(() => undefined);
  return () => {
    active = false;
    void commands.setQuitFlushReady(false).catch(() => undefined);
    void subscription.then((unlisten) => unlisten()).catch(() => undefined);
  };
}

/** Whether Rust reports the provider as holding the named draft as last edited. */
export function isOnProvider(drafts: DraftSummary[] | undefined, draftId: string | null): boolean {
  if (draftId === null) {
    return false;
  }
  return drafts?.find((draft) => draft.id === draftId)?.onProvider ?? false;
}

export function draftTitle(draft: DraftSummary): string {
  return draft.subject.trim() === "" ? "(no subject)" : draft.subject;
}

export function draftRecipients(draft: DraftSummary): string {
  return draft.recipients.trim() === "" ? "No recipients yet" : draft.recipients;
}
