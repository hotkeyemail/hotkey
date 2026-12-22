import {
  type InfiniteData,
  type UseInfiniteQueryResult,
  useInfiniteQuery,
  useQueryClient,
} from "@tanstack/react-query";
import { useMemo } from "react";
import type { Listing } from "../../../lib/conversations";
import { searchQuery, showMoreResults } from "../../../lib/search";
import type { SearchResponse_Serialize, SearchScope } from "../../../lib/tauri/generated/bindings";
import { listingFromSearch } from "../helpers/search-listing";

/**
 * The conversations a search of `scope` has loaded so far as one listing, its query, and
 * `showMore` to load the next page. Nothing is requested while there is no `text`.
 */
export function useSearchResults(
  scope: SearchScope,
  text: string | undefined,
  unreadOnly: boolean,
): {
  query: UseInfiniteQueryResult<InfiniteData<SearchResponse_Serialize>>;
  listing: Listing | undefined;
  showMore: () => void;
} {
  const queryClient = useQueryClient();
  const search = searchQuery(scope, text ?? "", unreadOnly);
  const query = useInfiniteQuery({ ...search, enabled: text !== undefined });
  const { kind } = scope;
  const listing = useMemo(
    () => (query.data ? listingFromSearch(kind, query.data.pages) : undefined),
    [kind, query.data],
  );
  const showMore = () => void showMoreResults(queryClient, search);
  return { query, listing, showMore };
}
