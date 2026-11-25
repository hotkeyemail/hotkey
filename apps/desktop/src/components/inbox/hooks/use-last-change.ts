import { useQuery, useQueryClient } from "@tanstack/react-query";
import {
  type LastChange,
  lastChangeQuery,
  type RecordedChange,
  rememberLastChange,
} from "../../../lib/organize-undo";

export function useLastChange(): {
  lastChange: LastChange | null;
  setLastChange: (change: RecordedChange | null) => void;
} {
  const queryClient = useQueryClient();
  const { data } = useQuery(lastChangeQuery);
  return {
    lastChange: data ?? null,
    setLastChange: (change) => rememberLastChange(queryClient, change),
  };
}
