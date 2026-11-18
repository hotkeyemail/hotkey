import { createFileRoute } from "@tanstack/react-router";
import { ShortcutsStep } from "../components/onboarding/shortcuts";
import { describeError } from "../lib/error";
import { defaults } from "../lib/shortcuts/core";
import { shortcutConfigQuery } from "../lib/shortcuts/storage";

export const Route = createFileRoute("/onboarding/shortcuts")({
  loader: async ({ context: { queryClient } }) => {
    // A failed read falls back to defaults so setup can still finish; the step says so.
    try {
      const config = await queryClient.ensureQueryData(shortcutConfigQuery);
      return { config: config ?? defaults, loadError: null };
    } catch (error) {
      return { config: defaults, loadError: describeError(error) };
    }
  },
  component: ShortcutsStep,
});
