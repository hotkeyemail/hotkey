import { createFileRoute } from "@tanstack/react-router";
import { AccountStep } from "../components/onboarding/account";

export const Route = createFileRoute("/onboarding/account")({
  component: AccountStep,
});
