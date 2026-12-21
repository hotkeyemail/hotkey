import { joinEntries, type Listing, listEntryOf } from "../../../lib/conversations";
import type { SearchResponse_Serialize, SearchScope } from "../../../lib/tauri/generated/bindings";

/**
 * The loaded pages of a search as list rows. `total` is the number shown, and coverage is
 * the most recently read page's.
 */
export function listingFromSearch(
  kind: SearchScope["kind"],
  pages: readonly SearchResponse_Serialize[],
): Listing | undefined {
  const last = pages.at(-1);
  if (last === undefined) {
    return undefined;
  }
  const entries = joinEntries(pages.map((page) => page.conversations.map(listEntryOf)));
  return {
    entries,
    total: entries.length,
    coverage: last.coverage,
    older: last.older,
    newer: null,
    search: {
      coverage: last.coverage,
      moreAvailable: last.older !== null,
      accounts: kind === "allAccounts" ? last.accountCoverage : undefined,
    },
  };
}
