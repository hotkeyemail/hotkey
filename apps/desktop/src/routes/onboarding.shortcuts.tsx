import { createFileRoute } from "@tanstack/react-router";
import { ShortcutsStep } from "../components/onboarding/shortcuts";
import { describeError } from "../lib/error";
import { defaults, shortcutConfigQuery } from "../lib/shortcuts";

export const Route = createFileRoute("/onboarding/shortcuts")({
  loader: async ({ context: { queryClient } }) => {
    // A failed read falls back to defaults so setup can still finish; the step says so.
    try {
      const { config } = await queryClient.ensureQueryData(shortcutConfigQuery);
      return { config, loadError: null };
    } catch (error) {
      return { config: defaults, loadError: describeError(error) };
    }
  },
  component: ShortcutsStep,
});
