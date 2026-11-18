import { Outlet, useLocation } from "@tanstack/react-router";
import { onboardingSteps, stepIndexAtPath } from "../../lib/onboarding";
import { AsciiBackground } from "./ascii-background";
import "./onboarding.css";

/**
 * Window-wide translucent backdrop shared by every setup step. The animation
 * lives here so it keeps running while steps change.
 */
export function OnboardingLayout() {
  const pathname = useLocation({ select: (location) => location.pathname });
  const stepIndex = stepIndexAtPath(pathname);
  return (
    <div className="onboarding" data-step={onboardingSteps[stepIndex]?.id}>
      <AsciiBackground />
      <div className="onboarding-drag-region" data-tauri-drag-region />
      <main className="onboarding-content">
        <Outlet />
      </main>
    </div>
  );
}
