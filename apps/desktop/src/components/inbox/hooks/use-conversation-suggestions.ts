import { useQuery } from "@tanstack/react-query";
import { useEffect, useLayoutEffect, useRef } from "react";
import { useShortcuts } from "../../shortcuts/hooks/use-shortcuts";
import {
  conversationFactQueries,
  describeConversationSuggestions,
  type SuggestionScreen,
} from "../helpers/conversation-suggestions";

/** Offers the palette what suits the chosen conversation, until the screen goes away. */
export function useConversationSuggestions(screen: SuggestionScreen, canRemind: boolean): void {
  const { suggestionStore } = useShortcuts();
  const latest = useRef(screen);
  useLayoutEffect(() => {
    latest.current = screen;
  });
  const queries = conversationFactQueries(screen.targets);
  const signals = useQuery(queries.signals).data;
  const unsubscribe = useQuery(queries.unsubscribe).data;
  const invite = useQuery(queries.invite).data;
  const intent = useQuery(queries.intent).data;
  const attachments = useQuery(queries.attachments).data;
  useQuery(queries.analysis);
  const offered = describeConversationSuggestions({
    targets: screen.targets,
    facts: { signals, unsubscribe, invite, intent, attachments },
    canRemind,
    now: () => new Date(),
    screen: () => latest.current,
  });
  const release = useRef<() => void>(undefined);
  useEffect(() => {
    // The new list takes the old one's place. Releasing the old one first would publish an empty list.
    release.current = suggestionStore.register(
      offered.suggestions,
      offered.actionBoosts,
      offered.reading,
    );
  }, [suggestionStore, offered]);
  useEffect(() => () => release.current?.(), []);
}
