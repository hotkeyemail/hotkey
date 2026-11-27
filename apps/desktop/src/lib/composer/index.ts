import { DraftGoneError } from "../drafts";
import { describeError } from "../error";
import type { Draft_Serialize } from "../tauri/generated/bindings";

/**
 * The composer's editing buffer and its autosave.
 *
 * Rust owns the stored draft. Until a save is acknowledged, what the person typed lives
 * only in a `DraftSaver`, so it is unacknowledged: the saver keeps it, shows an honest
 * state, and never calls a draft saved merely because it accepted an edit. This module
 * does not talk to Rust itself; the caller supplies the save command.
 */

export const EMPTY_DRAFT: Draft_Serialize = {
  to: "",
  cc: "",
  bcc: "",
  subject: "",
  body: "",
  bodyHtmlV1: null,
  inReplyTo: null,
};

/** The `mailto:` fields a message can start from (RFC 6068); other headers are ignored. */
const MAILTO_FIELDS = ["to", "cc", "bcc", "subject", "body"] as const;

/**
 * The fields a `mailto:` link fills in, or `null` when the address is not one. Addresses
 * in the path and in `to` headers are combined, as are repeated `cc` and `bcc` headers.
 * Parts that are not valid percent-encoding are left out.
 */
export function draftFromMailto(href: string): Partial<Draft_Serialize> | null {
  if (!/^mailto:/i.test(href)) {
    return null;
  }
  const decode = (value: string) => {
    try {
      return decodeURIComponent(value).replace(/\r\n?/g, "\n");
    } catch {
      return "";
    }
  };
  const address = href.slice("mailto:".length);
  const queryStart = address.indexOf("?");
  const values: Record<(typeof MAILTO_FIELDS)[number], string[]> = {
    to: [decode(queryStart < 0 ? address : address.slice(0, queryStart))],
    cc: [],
    bcc: [],
    subject: [],
    body: [],
  };
  const query = queryStart < 0 ? "" : address.slice(queryStart + 1);
  for (const header of query.split("&")) {
    const separator = header.indexOf("=");
    const name = decode(separator < 0 ? header : header.slice(0, separator)).toLowerCase();
    const field = MAILTO_FIELDS.find((candidate) => candidate === name);
    if (field && separator >= 0) {
      values[field].push(decode(header.slice(separator + 1)));
    }
  }
  const list = (parts: string[]) => parts.filter((part) => part.trim()).join(", ");
  return {
    to: list(values.to),
    cc: list(values.cc),
    bcc: list(values.bcc),
    subject: values.subject[0] ?? "",
    body: values.body[0] ?? "",
  };
}

/** How long after the last keystroke an edit is saved. */
export const AUTOSAVE_DELAY_MS = 600;

/** Shown instead of replacing a message that could not be saved: nothing is thrown away. */
export const COMPOSER_UNSAVED_MESSAGE =
  "The message you are writing could not be saved yet, so Hotkey kept it open. Nothing was changed.";

export function sameDraft(first: Draft_Serialize, second: Draft_Serialize): boolean {
  return (
    first.to === second.to &&
    first.cc === second.cc &&
    first.bcc === second.bcc &&
    first.subject === second.subject &&
    first.body === second.body &&
    first.bodyHtmlV1 === second.bodyHtmlV1 &&
    first.inReplyTo === second.inReplyTo
  );
}

/**
 * What the composer can honestly say about the message in front of the person.
 *
 * - `idle`: nothing is stored and there is nothing to store yet (a blank message, or a
 *   reply nobody has edited).
 * - `saving`: changes are waiting for a save, or a save is in flight.
 * - `stored`: Rust acknowledged the latest text on this device.
 * - `failed`: the last save failed; the text is still in the composer.
 */
export type SaveStatus = "idle" | "saving" | "stored" | "failed";

/** The label for a save status. `onProvider` is Rust's report that the provider has it too. */
export function saveStatusLabel(status: SaveStatus, onProvider: boolean): string {
  switch (status) {
    case "idle":
      return "";
    case "saving":
      return "Saving…";
    case "stored":
      return onProvider ? "Saved" : "Saved on this device";
    case "failed":
      return "Not saved";
  }
}

/** What the composer renders: the buffer and where it stands. */
export type ComposerSnapshot = {
  /** Changes when a different message is opened, so the editor starts from its text. */
  key: number;
  accountId: number;
  /** Rust's ID for the stored draft; `null` until the first save is acknowledged. */
  draftId: string | null;
  draft: Draft_Serialize;
  status: SaveStatus;
  /** A safe explanation of the last failed save; empty unless `status` is `failed`. */
  failure: string;
};

/**
 * Stores the draft in an account (creating it when `draftId` is `null`) and resolves with
 * its ID. The account is the one the message currently belongs to.
 */
export type SaveDraft = (
  draftId: string | null,
  draft: Draft_Serialize,
  accountId: number,
) => Promise<string>;

/** Throws a stored draft away; used to remove the old copy after a message changes account. */
export type DiscardDraft = (accountId: number, draftId: string) => Promise<void>;

/** Runs `callback` after `delayMs` and returns a function that cancels it. */
export type Schedule = (callback: () => void, delayMs: number) => () => void;

const scheduleWithTimeout: Schedule = (callback, delayMs) => {
  const timer = setTimeout(callback, delayMs);
  return () => clearTimeout(timer);
};

export type DraftSaverOptions = {
  accountId: number;
  /** The stored draft being reopened, or `null` for a message that is not stored yet. */
  draftId: string | null;
  /**
   * The text as it is known to Rust (a reopened draft), or as Rust prefilled it (a reply).
   * Nothing is saved until the person changes it.
   */
  draft: Draft_Serialize;
  save: SaveDraft;
  /** Needed only by `changeAccount`. */
  discard?: DiscardDraft;
  onChange: (snapshot: ComposerSnapshot) => void;
  delayMs?: number;
  schedule?: Schedule;
};

let nextKey = 0;

/**
 * Keeps one composer's text and saves it a moment after the last edit.
 *
 * Saves run one at a time, so a second save never races the first one that is creating
 * the draft. Each save writes whatever the text is when its turn comes, so edits made
 * during a save are never lost and queued saves collapse into one.
 */
export class DraftSaver {
  private readonly key = nextKey++;
  /** The account whose draft this is. It changes only through `changeAccount`. */
  private accountId: number;
  private readonly save: SaveDraft;
  private readonly discard: DiscardDraft | undefined;
  private readonly onChange: (snapshot: ComposerSnapshot) => void;
  private readonly delayMs: number;
  private readonly schedule: Schedule;

  private draftId: string | null;
  private latest: Draft_Serialize;
  /** The text that needs no save: what Rust has, or what Rust prefilled. */
  private acknowledged: Draft_Serialize;
  private failure = "";
  private saving = false;
  private disposed = false;
  private cancelTimer: (() => void) | null = null;
  private queue: Promise<void> = Promise.resolve();

  constructor(options: DraftSaverOptions) {
    this.accountId = options.accountId;
    this.draftId = options.draftId;
    this.latest = options.draft;
    this.acknowledged = options.draft;
    this.save = options.save;
    this.discard = options.discard;
    this.onChange = options.onChange;
    this.delayMs = options.delayMs ?? AUTOSAVE_DELAY_MS;
    this.schedule = options.schedule ?? scheduleWithTimeout;
  }

  /** Where the composer stands now. */
  snapshot(): ComposerSnapshot {
    return {
      key: this.key,
      accountId: this.accountId,
      draftId: this.draftId,
      draft: this.latest,
      status: this.status(),
      failure: this.failure,
    };
  }

  /** Takes the person's latest text and saves it after a pause in typing. */
  edit(draft: Draft_Serialize): void {
    if (this.disposed) {
      return;
    }
    this.latest = draft;
    this.stopTimer();
    if (this.needsSave(false)) {
      this.cancelTimer = this.schedule(() => {
        this.cancelTimer = null;
        void this.enqueue(false);
      }, this.delayMs);
    }
    this.publish();
  }

  /**
   * Saves any pending edit now, for closing or leaving a field. Resolves `true` once
   * nothing is waiting to be saved; `false` when the save failed and the text is not stored.
   */
  async flush(): Promise<boolean> {
    this.stopTimer();
    await this.enqueue(false);
    return this.isSettled();
  }

  /**
   * Makes sure a stored draft holds the latest text, even if the person never edited a
   * reply, and returns its ID. Resolves `null` when the save failed.
   */
  async ensureStored(): Promise<string | null> {
    this.stopTimer();
    await this.enqueue(true);
    return this.isSettled() ? this.draftId : null;
  }

  /**
   * Moves the message to another account, which will send it. The text is stored in the
   * new account first and the old stored copy is discarded only afterwards, so the text
   * is never held by neither. It waits for saves in flight and leaves the message where
   * it was if the new account cannot store it.
   *
   * Resolves with a safe explanation when something failed, `null` otherwise. When only
   * discarding the old copy failed the message did move, and the explanation says an
   * old copy is left among that account's drafts.
   */
  changeAccount(accountId: number): Promise<string | null> {
    this.stopTimer();
    const turn = this.queue.then(() => this.moveTo(accountId));
    this.queue = turn.then(() => undefined);
    return turn;
  }

  private async moveTo(accountId: number): Promise<string | null> {
    if (this.disposed || accountId === this.accountId) {
      return null;
    }
    const text = this.latest;
    const previous = { accountId: this.accountId, draftId: this.draftId };
    this.saving = true;
    this.publish();
    let movedDraftId: string;
    try {
      movedDraftId = await this.save(null, text, accountId);
    } catch (error) {
      this.saving = false;
      this.publish();
      return describeError(error);
    }
    this.accountId = accountId;
    this.draftId = movedDraftId;
    this.acknowledged = text;
    this.failure = "";
    this.saving = false;

    let oldCopyProblem: string | null = null;
    if (previous.draftId !== null && this.discard) {
      try {
        await this.discard(previous.accountId, previous.draftId);
      } catch {
        oldCopyProblem =
          "The message will be sent from the new account, but its earlier copy is still among the first account's drafts.";
      }
    }
    // Edits made while moving are saved to the new account after the usual pause.
    this.edit(this.latest);
    return oldCopyProblem;
  }

  /** Waits for any save in flight without starting another, and returns the draft's ID. */
  async settle(): Promise<string | null> {
    this.stopTimer();
    await this.queue;
    return this.draftId;
  }

  /** Stops saving. Called once the message was sent, discarded or replaced. */
  dispose(): void {
    this.disposed = true;
    this.stopTimer();
  }

  private status(): SaveStatus {
    if (this.saving || this.cancelTimer !== null) {
      return "saving";
    }
    if (this.failure !== "") {
      return "failed";
    }
    return this.draftId === null ? "idle" : "stored";
  }

  /** `force` stores a message that was never edited, as sending needs a stored draft. */
  private needsSave(force: boolean): boolean {
    if (force && this.draftId === null) {
      return true;
    }
    return !sameDraft(this.latest, this.acknowledged);
  }

  private isSettled(): boolean {
    return !this.needsSave(false) && this.failure === "";
  }

  private stopTimer(): void {
    this.cancelTimer?.();
    this.cancelTimer = null;
  }

  private publish(): void {
    if (!this.disposed) {
      this.onChange(this.snapshot());
    }
  }

  private enqueue(force: boolean): Promise<void> {
    const turn = this.queue.then(() => this.saveOnce(force));
    this.queue = turn;
    return turn;
  }

  private async saveOnce(force: boolean): Promise<void> {
    if (this.disposed) {
      return;
    }
    if (!this.needsSave(force)) {
      // A failure no longer matters if the text went back to what is already stored.
      this.failure = "";
      this.publish();
      return;
    }
    const gone = await this.saveLatest();
    // Once is enough: a new draft cannot be gone. A blank message needs no new draft.
    if (gone && this.needsSave(false)) {
      await this.saveLatest();
    }
    this.publish();
  }

  /** Saves the current text. Resolves `true` when Rust no longer has the draft. */
  private async saveLatest(): Promise<boolean> {
    const text = this.latest;
    this.saving = true;
    this.failure = "";
    this.publish();
    try {
      this.draftId = await this.save(this.draftId, text, this.accountId);
      this.acknowledged = text;
      return false;
    } catch (error) {
      if (error instanceof DraftGoneError) {
        // Sent or discarded in the meantime. The text is still here, so it is stored
        // again as a new draft rather than lost.
        this.draftId = null;
        this.acknowledged = EMPTY_DRAFT;
        return true;
      }
      this.failure = describeError(error);
      return false;
    } finally {
      this.saving = false;
    }
  }
}
