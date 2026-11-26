import { Button } from "@hotkey/ui";
import { useNavigate } from "@tanstack/react-router";
import type { ReactNode } from "react";
import { type OnboardingStepId, previousStep } from "../../lib/onboarding";
import { useStepKeys } from "./hooks/use-step-keys";

type StepFrameProps = {
  step: OnboardingStepId;
  title: string;
  description: string;
  children: ReactNode;
  /** Runs on Enter when the focused control does not handle Enter itself. */
  onContinue?: () => void;
  /** Runs on Escape and from the Back button. Defaults to the previous step; `null` removes both. */
  onBack?: (() => void) | null;
  backLabel?: string;
  primaryAction?: ReactNode;
};

/** Shared layout for every setup step after the welcome screen. */
export function StepFrame({
  step,
  title,
  description,
  children,
  onContinue,
  onBack,
  backLabel = "Back",
  primaryAction,
}: StepFrameProps) {
  const navigate = useNavigate();
  const previous = previousStep(step);

  let handleBack: (() => void) | undefined;
  if (onBack === undefined) {
    handleBack = previous ? () => void navigate({ to: previous.path }) : undefined;
  } else {
    handleBack = onBack ?? undefined;
  }

  useStepKeys({ onContinue, onBack: handleBack });

  return (
    <section className="onboarding-step" aria-labelledby="onboarding-title">
      <header className="onboarding-step-header">
        <h1 id="onboarding-title">{title}</h1>
        <p>{description}</p>
      </header>
      <div className="onboarding-step-body">{children}</div>
      <footer className="onboarding-step-footer">
        <div>
          {handleBack && (
            <Button variant="ghost" onClick={handleBack}>
              {backLabel}
              <kbd>Esc</kbd>
            </Button>
          )}
        </div>
        <div>{primaryAction}</div>
      </footer>
    </section>
  );
}
