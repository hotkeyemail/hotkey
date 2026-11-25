import { createContext } from "react";
import type { ActionId, CommandId, Config, Context } from "../../lib/shortcuts/core";
import type { ShortcutOverrideRemoval } from "../../lib/shortcuts/storage";
import type { SuggestionStore } from "../../lib/shortcuts/suggestions";

export type Action = {
  run: () => void;
  unavailable?: string;
  title?: string;
  fallbackShortcut?: CommandId;
};

export type Shortcuts = {
  config: Config;
  issues: string[];
  pending: string[];
  save: (
    config: Config,
    baseline: Config,
    removals?: ShortcutOverrideRemoval[],
  ) => Promise<Config | null>;
  label: (id: CommandId) => string;
  title: (id: ActionId) => string | undefined;
  hint: (id: ActionId) => string;
  execute: (id: ActionId) => void;
  context: Context;
  notice: string;
  unavailable: (id: ActionId) => string | undefined;
  register: (id: CommandId, action: Action) => () => void;
  suggestionStore: SuggestionStore;
  runSuggestion: (id: string) => void;
};

export const ShortcutContext = createContext<Shortcuts | null>(null);
