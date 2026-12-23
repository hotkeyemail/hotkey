import { createContext } from "react";
import type {
  ActionId,
  CommandId,
  Config,
  ShortcutOverrideRemoval,
  SuggestionStore,
} from "../../lib/shortcuts";
import type { CommandRuntime } from "./helpers/command-runtime";

export type Shortcuts = {
  config: Config;
  issues: string[];
  save: (
    config: Config,
    baseline: Config,
    removals?: ShortcutOverrideRemoval[],
  ) => Promise<Config | null>;
  label: (id: CommandId) => string;
  describe: CommandRuntime["describe"];
  paletteRows: CommandRuntime["paletteRows"];
  execute: (id: ActionId) => void;
  notice: string;
  register: CommandRuntime["register"];
  suggestionStore: SuggestionStore;
  runSuggestion: (id: string) => void;
};

export const ShortcutContext = createContext<Shortcuts | null>(null);
