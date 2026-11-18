import { createFileRoute } from "@tanstack/react-router";
import { WelcomeStep } from "../components/onboarding/welcome";

export const Route = createFileRoute("/onboarding/")({
  component: WelcomeStep,
});
