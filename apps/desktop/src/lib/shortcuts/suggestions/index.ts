import type { ActionBoosts, PaletteSuggestion } from "../palette";

export type RegisteredSuggestion = PaletteSuggestion & { run: () => Promise<string> };

export type SuggestionStore = {
  snapshot: () => readonly PaletteSuggestion[];
  subscribe: (listener: () => void) => () => void;
  register: (
    suggestions: readonly RegisteredSuggestion[],
    actionBoosts?: ActionBoosts,
  ) => () => void;
  actionBoosts: () => ActionBoosts;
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

function signature(suggestions: readonly PaletteSuggestion[], boosts: ActionBoosts): string {
  return JSON.stringify([suggestions, boosts]);
}

export function createSuggestionStore(): SuggestionStore {
  let runnable: readonly RegisteredSuggestion[] = [];
  let published = none;
  let boosts: ActionBoosts = {};
  let publishedSignature = signature(none, boosts);
  const listeners = new Set<() => void>();

  const publish = (next: readonly PaletteSuggestion[], nextBoosts: ActionBoosts) => {
    const nextSignature = signature(next, nextBoosts);
    if (nextSignature === publishedSignature) {
      return;
    }
    boosts = nextBoosts;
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
    register: (suggestions, actionBoosts = {}) => {
      runnable = suggestions;
      publish(suggestions.map(describe), actionBoosts);
      return () => {
        if (runnable === suggestions) {
          runnable = [];
          publish(none, {});
        }
      };
    },
    run: (id) => runnable.find((suggestion) => suggestion.id === id)?.run(),
  };
}
