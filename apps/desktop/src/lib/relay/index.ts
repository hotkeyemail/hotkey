import { type QueryClient, queryOptions } from "@tanstack/react-query";
import { commands, events } from "../tauri/generated/bindings";

export const relayStatusQuery = queryOptions({
  queryKey: ["relay-status"],
  queryFn: () => commands.relayStatus(),
});

export function observeRelayStatus(queryClient: QueryClient): () => void {
  let active = true;
  const subscription = events.relayStatusChanged.listen(() => {
    if (active) {
      void queryClient.invalidateQueries({ queryKey: relayStatusQuery.queryKey });
    }
  });
  void subscription
    .then(() => {
      if (active) {
        void queryClient.invalidateQueries({ queryKey: relayStatusQuery.queryKey });
      }
    })
    .catch(() => undefined);
  return () => {
    active = false;
    void subscription.then((unlisten) => unlisten()).catch(() => undefined);
  };
}
