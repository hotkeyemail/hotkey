import { Toaster } from "@hotkey/ui";
import { Outlet, useLocation } from "@tanstack/react-router";
import { onboardingSteps, stepIndexAtPath } from "../../lib/onboarding";
import type { AppToastData } from "../../lib/toasts";
import { toastIcon } from "../shell/toast-icon";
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
      <Toaster<AppToastData>
        isHidden={({ data }) => data?.canUndo !== undefined || data?.send !== undefined}
        renderIcon={({ data }) => toastIcon(data?.icon)}
      />
    </div>
  );
}
