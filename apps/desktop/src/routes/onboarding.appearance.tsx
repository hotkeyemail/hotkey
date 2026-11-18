import { createFileRoute } from "@tanstack/react-router";
import { AppearanceStep } from "../components/onboarding/appearance";

export const Route = createFileRoute("/onboarding/appearance")({
  component: AppearanceStep,
});
