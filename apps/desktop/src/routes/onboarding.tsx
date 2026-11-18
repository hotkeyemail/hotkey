import { createFileRoute } from "@tanstack/react-router";
import { OnboardingLayout } from "../components/onboarding/layout";

export const Route = createFileRoute("/onboarding")({
  component: OnboardingLayout,
});
