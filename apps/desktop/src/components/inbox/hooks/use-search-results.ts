import { useInfiniteQuery } from "@tanstack/react-query";
import { useMemo } from "react";
import { listingFromSearch, searchQuery } from "../../../lib/search";
import type { SearchScope } from "../../../lib/tauri/generated/bindings";

/**
 * The conversations a search of `scope` has loaded so far as one listing, and the query that
 * loads the next page when asked. Nothing is requested while there is no `text`.
 */
export function useSearchResults(
  scope: SearchScope,
  text: string | undefined,
  unreadOnly: boolean,
) {
  const query = useInfiniteQuery({
    ...searchQuery(scope, text ?? "", unreadOnly),
    enabled: text !== undefined,
  });
  const { kind } = scope;
  const listing = useMemo(
    () => (query.data ? listingFromSearch(kind, query.data.pages) : undefined),
    [kind, query.data],
  );
  return { query, listing };
}
