import { describeError } from "../error";
import type { Change, OrganizeRequest, RestoreReminderRequest } from "../tauri/generated/bindings";
import { appToasts, type ToastIconName } from "../toasts";

/** A change to mail or a reminder, and what reverses it. */
export type RecordedChange = {
  /** Past-tense description, the title of the notification. */
  summary: string;
  icon: ToastIconName;
  /**
   * One request for each message operation the change recorded. A change to a conversation
   * records one per message; undoing it sends them all.
   */
  undo: OrganizeRequest[];
  reminder?: { accountId: number; threadId: number; previousDueAt: string | null };
  /** The conversation to select again once the change is undone. */
  threadKey: string;
};

/** How Rust is asked to reverse a change. Each call rejects when Rust refuses it. */
export type Reversals = {
  /** Reverses one recorded message operation. */
  organizeMessage: (request: OrganizeRequest) => Promise<unknown>;
  /** Puts back a reminder's earlier time, or removes the reminder if it had none. */
  restoreReminder: (request: RestoreReminderRequest) => Promise<unknown>;
};

/** How an Undo ended. A `problem` is ready to show: how much was refused, and why. */
export type UndoResult =
  /** All of it was reversed, and no newer change was made. */
  | { kind: "undone"; threadKey: string }
  /** Some or all of it was refused, which is offered again. */
  | { kind: "refused"; problem: string }
  /** A newer change was made meanwhile, so nothing is offered again whatever was refused. */
  | { kind: "replaced"; problem: string | undefined };

/** An Undo that started and has not finished. */
export type RunningUndo = {
  change: RecordedChange;
  /**
   * Finishes the Undo: confirms it, or offers `refused` again for another attempt. Says whether
   * its change was still the latest. When a newer one replaced it, nothing is offered again.
   */
  finish: (refused?: RecordedChange) => "latest" | "replaced";
};

/** The one change that can be undone, with its notification and time limit. */
export type UndoOffer = {
  /** Offers Undo for a change just made, in place of any earlier one. */
  offer: (change: RecordedChange) => void;
  /** The change Undo would reverse now, or nothing once its offer is over. */
  latest: () => RecordedChange | null;
  /** Starts undoing the latest change. Nothing if there is none, or its Undo already runs. */
  startUndo: () => RunningUndo | undefined;
  /**
   * Undoes the latest change, trying every reversal. Nothing if there is no change to undo, or
   * while any Undo runs.
   */
  undo: (reversals: Reversals) => Promise<UndoResult> | undefined;
  isUndoRunning: () => boolean;
  /** Calls `listener` when the offer changes or an Undo starts or finishes. Returns the way to stop. */
  subscribe: (listener: () => void) => () => void;
};

/** Runs a callback after a delay in milliseconds. Returns the way to cancel it. */
type Schedule = (delay: number, callback: () => void) => () => void;

/** One offer, which is its own identity: the same change offered twice is two offers. */
type Offer = { change: RecordedChange; notification: string; cancelExpiry: () => void };

const OFFER_LASTS = 8000;
const CONFIRMATION_LASTS = 5000;
const CONFIRMATION = "undo-confirmation";
const relocatingIcons: ReadonlySet<ToastIconName> = new Set(["archive", "trash", "spam", "folder"]);

/** What Rust refused to reverse, and why. */
type Refusal = { change: RecordedChange; problem: string };

async function reverse(
  change: RecordedChange,
  { organizeMessage, restoreReminder }: Reversals,
): Promise<Refusal | null> {
  if (change.reminder) {
    try {
      await restoreReminder(change.reminder);
      return null;
    } catch (error) {
      return { change, problem: describeError(error) };
    }
  }
  const refused: OrganizeRequest[] = [];
  let firstError: unknown;
  for (const request of change.undo) {
    try {
      await organizeMessage(request);
    } catch (error) {
      firstError ??= error;
      refused.push(request);
    }
  }
  return refused.length === 0
    ? null
    : {
        change: { ...change, undo: refused },
        problem: `${refused.length} of ${change.undo.length} changes could not be undone. ${describeError(firstError)}`,
      };
}

export function createUndoOffer(
  toasts: Pick<typeof appToasts, "add" | "close">,
  schedule: Schedule,
): UndoOffer {
  let open: Offer | null = null;
  /** Stays after its offer is over, so an older Undo cannot be offered again past it. */
  let newest: Offer | null = null;
  let offers = 0;
  const undoing = new Set<Offer>();
  const listeners = new Set<() => void>();

  function announce(): void {
    for (const listener of listeners) {
      listener();
    }
  }

  /** Makes `next` the open offer before closing the last notification, which then does nothing. */
  function replaceWith(next: Offer | null): void {
    const previous = open;
    open = next;
    if (previous) {
      previous.cancelExpiry();
      toasts.close(previous.notification);
    }
  }

  function end(offer: Offer): void {
    if (open === offer) {
      replaceWith(null);
      announce();
    }
  }

  function offerChange(change: RecordedChange): void {
    offers += 1;
    const offer: Offer = {
      change,
      notification: `undo-offer-${offers}`,
      cancelExpiry: schedule(OFFER_LASTS, () => end(offer)),
    };
    newest = offer;
    replaceWith(offer);
    toasts.close(CONFIRMATION);
    toasts.add({
      id: offer.notification,
      title: change.summary,
      timeout: 0,
      actionProps: { children: "Undo" },
      data: { icon: change.icon, canUndo: () => open === offer },
      onClose: () => end(offer),
    });
    announce();
  }

  /** Confirms an Undo of a mail change, which otherwise only takes the notification away. */
  function confirm({ icon, summary }: RecordedChange): void {
    toasts.add({
      id: CONFIRMATION,
      title: relocatingIcons.has(icon) ? "Restored" : "Change undone",
      description: `Undone: ${summary}`,
      timeout: CONFIRMATION_LASTS,
      data: { icon: "undo" },
    });
  }

  function finish(offer: Offer, refused: RecordedChange | undefined): "latest" | "replaced" {
    undoing.delete(offer);
    if (!refused && !offer.change.reminder) {
      confirm(offer.change);
    }
    if (newest !== offer) {
      announce();
      return "replaced";
    }
    if (refused) {
      offerChange(refused);
    } else {
      replaceWith(null);
      announce();
    }
    return "latest";
  }

  function settle(offer: Offer, refusal: Refusal | null): UndoResult {
    const replaced = newest !== offer;
    if (refusal) {
      if (replaced) {
        return { kind: "replaced", problem: refusal.problem };
      }
      offerChange(refusal.change);
      return { kind: "refused", problem: refusal.problem };
    }
    if (!replaced) {
      replaceWith(null);
    }
    if (!offer.change.reminder) {
      confirm(offer.change);
    }
    return replaced
      ? { kind: "replaced", problem: undefined }
      : { kind: "undone", threadKey: offer.change.threadKey };
  }

  /** Always ends the Undo, even on an unexpected failure: every action waits while one runs. */
  async function run(offer: Offer, reversals: Reversals): Promise<UndoResult> {
    undoing.add(offer);
    try {
      announce();
      return settle(offer, await reverse(offer.change, reversals));
    } finally {
      undoing.delete(offer);
      announce();
    }
  }

  return {
    offer: offerChange,
    undo: (reversals) => (open === null || undoing.size > 0 ? undefined : run(open, reversals)),
    startUndo() {
      const offer = open;
      if (offer === null || undoing.has(offer)) {
        return undefined;
      }
      undoing.add(offer);
      announce();
      return { change: offer.change, finish: (refused) => finish(offer, refused) };
    },
    isUndoRunning: () => undoing.size > 0,
    latest: () => open?.change ?? null,
    subscribe(listener) {
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    },
  };
}

/** The window's one Undo offer, which outlives the list on screen. */
export const undoOffer: UndoOffer = createUndoOffer(appToasts, (delay, callback) => {
  const timer = setTimeout(callback, delay);
  return () => clearTimeout(timer);
});

/** The icon for the notification of an organizing change. */
export function organizeIcon(change: Change): ToastIconName {
  switch (change.kind) {
    case "move":
      return change.folder;
    case "setUnread":
      return change.unread ? "unread" : "read";
    case "setStarred":
      return "star";
    case "moveToMailbox":
    case "addLabel":
    case "removeLabel":
    case "undo":
      return "folder";
  }
}
