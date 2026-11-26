import { Button } from "@hotkey/ui";
import { useNavigate } from "@tanstack/react-router";
import appIcon from "../../../src-tauri/icons/icon.png";
import { nextStep } from "../../lib/onboarding";
import { useStepKeys } from "./hooks/use-step-keys";

const welcomeNextStep = nextStep("welcome");

export function WelcomeStep() {
  const navigate = useNavigate();

  const continueToNextStep = () => {
    if (welcomeNextStep) {
      void navigate({ to: welcomeNextStep.path });
    }
  };

  useStepKeys({ onContinue: continueToNextStep });

  return (
    <section className="onboarding-welcome" aria-labelledby="onboarding-title">
      <img className="onboarding-logo" src={appIcon} alt="" width={112} height={112} />
      <h1 id="onboarding-title">Welcome to Hotkey</h1>
      <p className="onboarding-tagline">The Email Client For What's Next</p>
      <Button size="lg" className="onboarding-primary" onClick={continueToNextStep}>
        Continue<kbd>↵</kbd>
      </Button>
      <p className="onboarding-footnote">Local-first · Keyboard-driven · No Hotkey account</p>
    </section>
  );
}
