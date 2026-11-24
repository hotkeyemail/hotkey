import type { CommandId } from "../core";

export type RegisteredMetadata = { title?: string; fallbackShortcut?: CommandId };

export function metadataChanged(
  previous: RegisteredMetadata | undefined,
  next: RegisteredMetadata,
): boolean {
  return previous?.title !== next.title || previous?.fallbackShortcut !== next.fallbackShortcut;
}
