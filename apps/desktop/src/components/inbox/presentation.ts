import type { Arrival } from "../../lib/reader-swap";
import type { EmailAddress } from "../../lib/tauri/generated/bindings";

/** Shown for a message whose sender has neither a name nor an address. */
const UNKNOWN_SENDER = "Unknown sender";

/** The name a person goes by, else their address, as Rust stored them. */
export function senderName(sender: EmailAddress): string {
  return sender.name ?? (sender.address === "" ? UNKNOWN_SENDER : sender.address);
}

/** The address shown under the name, or null when it would only repeat the name. */
export function senderAddress(sender: EmailAddress): string | null {
  if (sender.name === null || sender.address === "") {
    return null;
  }
  return sender.address;
}

/** One recipient as a reader lists them: "Name <address>" or just the address. */
export function recipientLabel(recipient: EmailAddress): string {
  if (recipient.name === null) {
    return recipient.address;
  }
  return `${recipient.name} <${recipient.address}>`;
}

/**
 * One or two letters standing in for the sender: the first letters of the first two
 * words of their name, or the first letter of their address. Uses whole characters,
 * so an emoji or accented capital is never split.
 */
export function initials(sender: EmailAddress): string {
  const source = sender.name ?? sender.address;
  const words = source.split(/\s+/).filter((word) => word !== "");
  const letters = words.slice(0, 2).map((word) => Array.from(word)[0] ?? "");
  const text = letters.join("");
  return text === "" ? "?" : text.toLocaleUpperCase();
}

const shortDate = new Intl.DateTimeFormat(undefined, { month: "short", day: "numeric" });
const fullDate = new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "short" });

export function messageTime(
  receivedAt: string,
  detail: "short" | "full",
): { dateTime: string; label: string } | null {
  const date = new Date(Number(receivedAt));
  if (!Number.isFinite(date.getTime())) {
    return null;
  }
  const format = detail === "short" ? shortDate : fullDate;
  return { dateTime: date.toISOString(), label: format.format(date) };
}

/** How much of a collapsed message's text is shown. */
const PREVIEW_LENGTH = 110;

/**
 * The first words of a message as one line, for a collapsed message in a conversation. Line
 * breaks and runs of spaces become single spaces, and a longer text ends in an ellipsis.
 */
export function bodyPreview(body: string): string {
  const text = body
    .split(/\s+/)
    .filter((word) => word !== "")
    .join(" ");
  const characters = Array.from(text);
  if (characters.length <= PREVIEW_LENGTH) {
    return text;
  }
  return `${characters.slice(0, PREVIEW_LENGTH).join("").trimEnd()}…`;
}

export type ListMove = "first" | "last" | "next" | "previous";

const arrivals: Record<ListMove, Arrival> = {
  next: { kind: "stepped", direction: "forward" },
  previous: { kind: "stepped", direction: "backward" },
  first: { kind: "jumped", direction: "forward" },
  last: { kind: "jumped", direction: "backward" },
};

export function arrivalAfter(move: ListMove): Arrival {
  return arrivals[move];
}

/**
 * The row a list-navigation command selects. With nothing selected (an alert's conversation
 * was not listed) `next` and `first` choose the first row and `previous` and `last` the
 * last, so the keyboard can always enter the list. Undefined when there are no rows.
 */
export function rowAfterMove(
  keys: readonly string[],
  selectedKey: string | undefined,
  move: ListMove,
): string | undefined {
  if (keys.length === 0) {
    return undefined;
  }
  const last = keys.length - 1;
  const current = selectedKey === undefined ? -1 : keys.indexOf(selectedKey);
  if (current === -1) {
    return keys[move === "previous" || move === "last" ? last : 0];
  }
  if (move === "first") {
    return keys[0];
  }
  if (move === "last") {
    return keys[last];
  }
  return keys[Math.max(0, Math.min(last, current + (move === "next" ? 1 : -1)))];
}
