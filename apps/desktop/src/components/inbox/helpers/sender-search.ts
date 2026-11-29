import type { PaletteSuggestion } from "../../../lib/shortcuts/palette";
import type { EmailAddress } from "../../../lib/tauri/generated/bindings";
import { senderName } from "../presentation";

const SENDER_SEARCH_CONFIDENCE = 0;

export type SenderSearchSuggestion = PaletteSuggestion & { query: string };

export function senderSearchSuggestion(sender: EmailAddress): SenderSearchSuggestion | undefined {
  const address = sender.address.trim();
  if (address === "" || /\s/.test(address)) {
    return undefined;
  }
  return {
    id: `search-sender:${address.toLowerCase()}`,
    title: `Search mail from ${senderName(sender)}`,
    evidence: address,
    icon: "search",
    confidence: SENDER_SEARCH_CONFIDENCE,
    keywords: ["search", "from", "sender", "find", "mail", address],
    query: `from:${address}`,
  };
}
