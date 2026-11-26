import { type QueryClient, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  type LastChange,
  lastChangeQuery,
  type RecordedChange,
  readLastChange,
  rememberLastChange,
  scheduleExpiry,
  UNDONE_TOAST_ID,
} from "../../../lib/organize-undo";
import { appToasts } from "../../../lib/toasts";

const activeToastIds = new WeakMap<QueryClient, string>();
let nextToastId = 0;

export function useLastChange(): {
  lastChange: LastChange | null;
  setLastChange: (change: RecordedChange | null) => void;
} {
  const queryClient = useQueryClient();
  const { data } = useQuery(lastChangeQuery);
  return {
    lastChange: data ?? null,
    setLastChange: (change) => {
      const previousToastId = activeToastIds.get(queryClient);
      const toastId = `organize-undo-${++nextToastId}`;
      const clearIfCurrent = rememberLastChange(queryClient, change, scheduleExpiry, () =>
        appToasts.close(toastId),
      );
      if (previousToastId) {
        activeToastIds.delete(queryClient);
        appToasts.close(previousToastId);
      }
      if (change) {
        appToasts.close(UNDONE_TOAST_ID);
        const recordedChange = readLastChange(queryClient);
        activeToastIds.set(queryClient, toastId);
        appToasts.add({
          id: toastId,
          title: change.summary,
          timeout: 0,
          actionProps: { children: "Undo" },
          data: {
            icon: change.icon,
            canUndo: (candidate) =>
              candidate !== null &&
              candidate.id === recordedChange?.id &&
              readLastChange(queryClient)?.id === candidate.id,
          },
          onClose: () => {
            if (activeToastIds.get(queryClient) === toastId) {
              activeToastIds.delete(queryClient);
            }
            clearIfCurrent?.();
          },
        });
      }
    },
  };
}
