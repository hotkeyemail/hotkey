import { useQueries } from "@tanstack/react-query";
import { type FolderEntry, folderEntries } from "../../../lib/folders";
import { searchBy } from "../../../lib/fuzzy";
import { mailboxesQuery } from "../../../lib/mailboxes";
import { useAccounts } from "../../accounts/hooks/use-accounts";

/** The most folders the palette lists at once; typing narrows them. */
const MAX_FOLDER_RESULTS = 8;

/**
 * The folders of every account that match what was typed, best first. Nothing is listed before
 * typing, so the commands stay the first thing the palette shows.
 */
export function useFolderResults(
  query: string,
): (FolderEntry & { accountLabel: string | undefined })[] {
  const { accounts } = useAccounts();
  const lists = useQueries({ queries: accounts.map((account) => mailboxesQuery(account.id)) });
  if (query.trim() === "") {
    return [];
  }
  const entries = accounts.flatMap((account, index) =>
    folderEntries(account.id, lists[index]?.data ?? []).map((entry) => ({
      ...entry,
      accountLabel: accounts.length > 1 ? account.appearance.name : undefined,
    })),
  );
  return searchBy(entries, query, (entry) => entry.title).slice(0, MAX_FOLDER_RESULTS);
}
