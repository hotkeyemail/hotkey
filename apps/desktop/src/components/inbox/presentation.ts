export const senderName = (sender: string) => sender.split(" · ")[0];

/** The address shown under the name, or null when the sender has no separate address. */
export function senderAddress(sender: string): string | null {
  const address = sender.split(" · ")[1]?.trim();
  return address ? address : null;
}
export const initials = (sender: string) =>
  senderName(sender)
    .split(" ")
    .map((part) => part[0])
    .slice(0, 2)
    .join("");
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
