import { createRootRouteWithContext, Outlet } from "@tanstack/react-router";
import { useEffect } from "react";
import { UiPreferencesProvider } from "../components/ui-preferences";
import type { AppRouterContext } from "../lib/router";
import { announceWindowReady } from "../lib/window";

function RootLayout() {
  useEffect(() => {
    void announceWindowReady();
  }, []);

  return (
    <UiPreferencesProvider>
      <Outlet />
    </UiPreferencesProvider>
  );
}

/**
 * Only app-wide UI preferences live here. The mail shell is the `_app` layout
 * and first-run setup is `onboarding`, so each owns its own screen.
 */
export const Route = createRootRouteWithContext<AppRouterContext>()({ component: RootLayout });
