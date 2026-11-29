import type { ActionBoosts, PaletteSuggestion } from "../palette";

export type RegisteredSuggestion = PaletteSuggestion & { run: () => Promise<string> };

export type SuggestionStore = {
  snapshot: () => readonly PaletteSuggestion[];
  subscribe: (listener: () => void) => () => void;
  register: (
    suggestions: readonly RegisteredSuggestion[],
    actionBoosts?: ActionBoosts,
    working?: boolean,
  ) => () => void;
  actionBoosts: () => ActionBoosts;
  /** Whether the on-device model is still reading the selected message. */
  working: () => boolean;
  run: (id: string) => Promise<string> | undefined;
};

const none: readonly PaletteSuggestion[] = [];

function describe(suggestion: RegisteredSuggestion): PaletteSuggestion {
  const { id, title, evidence, confidence, keywords, icon, boost, fromModel } = suggestion;
  return {
    id,
    title,
    evidence,
    confidence,
    keywords,
    ...(icon ? { icon } : {}),
    ...(boost ? { boost } : {}),
    ...(fromModel ? { fromModel } : {}),
  };
}

function signature(
  suggestions: readonly PaletteSuggestion[],
  boosts: ActionBoosts,
  working: boolean,
): string {
  return JSON.stringify([suggestions, boosts, working]);
}

export function createSuggestionStore(): SuggestionStore {
  let runnable: readonly RegisteredSuggestion[] = [];
  let published = none;
  let boosts: ActionBoosts = {};
  let busy = false;
  let publishedSignature = signature(none, boosts, busy);
  const listeners = new Set<() => void>();

  const publish = (
    next: readonly PaletteSuggestion[],
    nextBoosts: ActionBoosts,
    nextBusy: boolean,
  ) => {
    const nextSignature = signature(next, nextBoosts, nextBusy);
    if (nextSignature === publishedSignature) {
      return;
    }
    boosts = nextBoosts;
    busy = nextBusy;
    published = next.length === 0 ? none : next;
    publishedSignature = nextSignature;
    for (const listener of listeners) {
      listener();
    }
  };

  return {
    snapshot: () => published,
    subscribe: (listener) => {
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    },
    actionBoosts: () => boosts,
    working: () => busy,
    register: (suggestions, actionBoosts = {}, working = false) => {
      runnable = suggestions;
      publish(suggestions.map(describe), actionBoosts, working);
      return () => {
        if (runnable === suggestions) {
          runnable = [];
          publish(none, {}, false);
        }
      };
    },
    run: (id) => runnable.find((suggestion) => suggestion.id === id)?.run(),
  };
}
