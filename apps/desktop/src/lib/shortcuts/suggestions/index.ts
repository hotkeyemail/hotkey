import type { PaletteSuggestion } from "../palette";

export type RegisteredSuggestion = PaletteSuggestion & { run: () => Promise<string> };

export type SuggestionStore = {
  snapshot: () => readonly PaletteSuggestion[];
  subscribe: (listener: () => void) => () => void;
  register: (suggestions: readonly RegisteredSuggestion[]) => () => void;
  run: (id: string) => Promise<string> | undefined;
};

const none: readonly PaletteSuggestion[] = [];

function describe(suggestion: RegisteredSuggestion): PaletteSuggestion {
  const { id, title, evidence, confidence, keywords, icon } = suggestion;
  return { id, title, evidence, confidence, keywords, ...(icon ? { icon } : {}) };
}

function signature(suggestions: readonly PaletteSuggestion[]): string {
  return JSON.stringify(suggestions);
}

export function createSuggestionStore(): SuggestionStore {
  let runnable: readonly RegisteredSuggestion[] = [];
  let published = none;
  let publishedSignature = signature(none);
  const listeners = new Set<() => void>();

  const publish = (next: readonly PaletteSuggestion[]) => {
    const nextSignature = signature(next);
    if (nextSignature === publishedSignature) {
      return;
    }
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
    register: (suggestions) => {
      runnable = suggestions;
      publish(suggestions.map(describe));
      return () => {
        if (runnable === suggestions) {
          runnable = [];
          publish(none);
        }
      };
    },
    run: (id) => runnable.find((suggestion) => suggestion.id === id)?.run(),
  };
}
