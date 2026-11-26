export type ComposerPlacement = "drafts" | "reply";

type Location = { pathname: string; search: object };

export function viewSignature({ pathname, search }: Location): string {
  const shown = Object.entries(search)
    .filter(([key, value]) => key !== "thread" && value !== undefined)
    .sort(([left], [right]) => left.localeCompare(right));
  return JSON.stringify([pathname, shown]);
}

export function composerPlacement(
  open: boolean,
  replyHome: string | null,
  location: Location,
): ComposerPlacement | null {
  if (!open) {
    return null;
  }
  if (location.pathname === "/drafts") {
    return "drafts";
  }
  return replyHome === viewSignature(location) ? "reply" : null;
}
