import { useInfiniteQuery } from "@tanstack/react-query";
import { useMemo } from "react";
import {
  conversationListQuery,
  type ListScope,
  listingFromPages,
} from "../../../lib/conversations";

/**
 * The continuous list of `scope`: every page loaded so far as one listing, and the query
 * that loads the next older page. Nothing is requested while `enabled` is false.
 */
export function useConversationList(scope: ListScope, unreadOnly: boolean, enabled: boolean) {
  const query = useInfiniteQuery({ ...conversationListQuery(scope, unreadOnly), enabled });
  const listing = useMemo(
    () => (query.data ? listingFromPages(query.data.pages) : undefined),
    [query.data],
  );
  return { query, listing };
}
