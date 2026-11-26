import { useQueryClient } from "@tanstack/react-query";
import { useEffect } from "react";
import type { ListEntry } from "../../../lib/conversations";
import { senderLogoQuery } from "../../../lib/sender-logos";
import { useUiPreferences } from "../../preferences/hooks/use-ui-preferences";

/**
 * Asks for the logo of every conversation in the list as soon as the list is shown, so the
 * reader already has it when a conversation opens instead of fetching it then. Rust
 * remembers what it fetched and asks the service at most four at a time; a logo that is
 * already fresh is not requested again, so a list that refreshes costs nothing.
 */
export function usePrefetchSenderLogos(entries: readonly ListEntry[]): void {
  const queryClient = useQueryClient();
  const { stored } = useUiPreferences();
  const enabled = stored.values.senderLogos;

  useEffect(() => {
    if (!enabled) {
      return;
    }
    for (const entry of entries) {
      void queryClient.prefetchQuery(
        senderLogoQuery({ accountId: entry.accountId, messageId: entry.message.id, enabled }),
      );
    }
  }, [enabled, entries, queryClient]);
}
