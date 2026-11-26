import { useQuery } from "@tanstack/react-query";
import { viewedAccountQuery } from "../../../lib/viewed-account";

/** The account viewed in this session, else the one Rust remembered from the last launch. */
export function useViewedAccount(): number | null {
  return useQuery(viewedAccountQuery).data ?? null;
}
