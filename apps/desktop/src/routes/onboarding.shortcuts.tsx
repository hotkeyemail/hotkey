import { createFileRoute } from "@tanstack/react-router";
import { ShortcutsStep } from "../components/onboarding/shortcuts";
import { describeError } from "../lib/error";
import { defaults, shortcutConfigQuery } from "../lib/shortcuts";

export const Route = createFileRoute("/onboarding/shortcuts")({
  loader: async ({ context: { queryClient } }) => {
    try {
      const { config } = await queryClient.ensureQueryData(shortcutConfigQuery);
      return { config, loadError: null };
    } catch (error) {
      return { config: defaults, loadError: describeError(error) };
    }
  },
  component: ShortcutsStep,
});
