import type { Config } from "../shortcuts/core";

/** Compare the displayed choices with the current cache, preserving fresh overrides. */
export function shortcutConfigForChoices(
  current: Config,
  choices: Pick<Config, "preset" | "singleKeys">,
): Config | null {
  if (current.preset === choices.preset && current.singleKeys === choices.singleKeys) {
    return null;
  }
  return { ...current, ...choices };
}
