import { createRootRouteWithContext, Outlet } from "@tanstack/react-router";
import { useEffect } from "react";
import { UiPreferencesProvider } from "../components/preferences/provider";
import { appInfoQuery, preferencesQuery } from "../lib/preferences";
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
export const Route = createRootRouteWithContext<AppRouterContext>()({
  // Both are local and fast. Waiting for them means the first paint already has the
  // saved theme and density, with no flash of the defaults.
  loader: async ({ context: { queryClient } }) => {
    await Promise.all([
      queryClient.ensureQueryData(preferencesQuery),
      queryClient.ensureQueryData(appInfoQuery),
    ]);
  },
  component: RootLayout,
});
