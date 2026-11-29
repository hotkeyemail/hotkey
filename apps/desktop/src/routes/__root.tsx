import { createRootRouteWithContext, Outlet } from "@tanstack/react-router";
import { useEffect } from "react";
import { UiPreferencesProvider } from "../components/preferences/provider";
import { appInfoQuery, preferencesQuery } from "../lib/preferences";
import { announceWindowReady } from "../lib/window";
import type { AppRouterContext } from "./router";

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
  loader: async ({ context: { queryClient } }) => {
    await Promise.all([
      queryClient.ensureQueryData(preferencesQuery),
      queryClient.ensureQueryData(appInfoQuery),
    ]);
  },
  component: RootLayout,
});
