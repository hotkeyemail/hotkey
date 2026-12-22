import { useQuery } from "@tanstack/react-query";
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { useUiPreferences } from "../../preferences/hooks/use-ui-preferences";
import { useShortcuts } from "../../shortcuts/hooks/use-shortcuts";
import {
  choiceForPalette,
  conversationFactQueries,
  describeConversationSuggestions,
  nothingChosen,
  type SuggestionScreen,
} from "../helpers/conversation-suggestions";

/** Offers the palette what suits the chosen conversation, until the screen goes away. */
export function useConversationSuggestions(screen: SuggestionScreen, canRemind: boolean): void {
  const { suggestionStore } = useShortcuts();
  const paletteOpen = useUiPreferences().overlay === "commands";
  const [previous, setPrevious] = useState(nothingChosen);
  const choice = choiceForPalette(previous, { targets: screen.targets, canRemind }, paletteOpen);
  if (choice !== previous) {
    setPrevious(choice);
  }
  const queries = conversationFactQueries(choice.targets);
  const signals = useQuery(queries.signals).data;
  const unsubscribe = useQuery(queries.unsubscribe).data;
  const invite = useQuery(queries.invite).data;
  const intent = useQuery(queries.intent).data;
  const attachments = useQuery(queries.attachments).data;
  useQuery(queries.analysis);
  const offered = describeConversationSuggestions({
    targets: choice.targets,
    facts: { signals, unsubscribe, invite, intent, attachments },
    canRemind: choice.canRemind,
    now: () => new Date(),
    screen,
  });
  const release = useRef<() => void>(undefined);
  // The store lives above the Inbox and is shared with other screens, so a render cannot write to
  // it: only an effect knows the render was kept. A layout effect leaves no moment in which the
  // palette could run a row of the render before.
  useLayoutEffect(() => {
    release.current = suggestionStore.register(
      offered.suggestions,
      offered.actionBoosts,
      offered.reading,
    );
  });
  // Separate, because a cleanup above would publish an empty list between two renders.
  useEffect(() => () => release.current?.(), []);
}
