import { Button, Toggle } from "@hotkey/ui";
import {
  CheckIcon as Check,
  MonitorIcon as Monitor,
  MoonIcon as Moon,
  SunIcon as Sun,
} from "@hotkey/ui/icons";
import { useNavigate } from "@tanstack/react-router";
import { nextStep } from "../../lib/onboarding";
import { useUiPreferences } from "../preferences/hooks/use-ui-preferences";
import { StepFrame } from "./step-frame";

const appearanceNextStep = nextStep("appearance");

const themeOptions = [
  { id: "light", label: "Light", icon: Sun },
  { id: "dark", label: "Dark", icon: Moon },
  { id: "system", label: "System", icon: Monitor },
] as const;

/** Choices apply to the live window immediately, so the backdrop previews them. */
export function AppearanceStep() {
  const preferences = useUiPreferences();
  const navigate = useNavigate();

  const continueToNextStep = () => {
    if (appearanceNextStep) {
      void navigate({ to: appearanceNextStep.path });
    }
  };

  return (
    <StepFrame
      step="appearance"
      title="Choose your light"
      description="Changes apply right away. You can adjust any of this later in Settings."
      onContinue={continueToNextStep}
      primaryAction={
        <Button className="onboarding-primary" onClick={continueToNextStep}>
          Continue<kbd>↵</kbd>
        </Button>
      }
    >
      <fieldset className="theme-options onboarding-themes">
        <legend className="sr-only">Theme (arrow keys switch)</legend>
        {themeOptions.map((theme) => {
          const chosen = preferences.theme === theme.id;
          return (
            <label key={theme.id} className={`theme-option ${theme.id} ${chosen ? "chosen" : ""}`}>
              <input
                type="radio"
                name="theme"
                className="sr-only"
                checked={chosen}
                onChange={() => preferences.setTheme(theme.id)}
              />
              <div className="theme-preview">
                <div />
                <section>
                  <i />
                  <i />
                  <i />
                </section>
                <article>
                  <i />
                  <i />
                </article>
              </div>
              <span>
                <theme.icon size={14} />
                {theme.label}
                {chosen && <Check size={14} />}
              </span>
            </label>
          );
        })}
      </fieldset>
      <div className="onboarding-settings">
        <div className="setting-row">
          <div>
            <strong>Compact message list</strong>
            <p>Fit more conversations on screen.</p>
          </div>
          <Toggle
            checked={preferences.compact}
            onChange={preferences.setCompact}
            label="Compact message list"
          />
        </div>
        <div className="setting-row">
          <div>
            <strong>Interface animations</strong>
            <p>Including this background. Turn off for a still interface.</p>
          </div>
          <Toggle
            checked={preferences.motion}
            onChange={preferences.setMotion}
            label="Interface animations"
          />
        </div>
        <div className="setting-row">
          <div>
            <strong>Sender logos</strong>
            <p>
              Show a company's logo next to its messages. Only the sender's domain is sent to
              Hotkey's logo service. Turn off to send nothing.
            </p>
          </div>
          <Toggle
            checked={preferences.stored.values.senderLogos}
            onChange={(senderLogos) => preferences.update({ senderLogos })}
            label="Sender logos"
          />
        </div>
      </div>
    </StepFrame>
  );
}
