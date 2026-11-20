import {
  type MutationOptions,
  type QueryClient,
  queryOptions,
  useMutation,
  useQueryClient,
} from "@tanstack/react-query";
import { describeIntegrationError } from "../error";
import {
  commands,
  type DesktopSettings_Serialize as DesktopSettings,
} from "../tauri/generated/bindings";
import { readCommand } from "../tauri/result";

/** The OS registration, not a prediction from a saved boolean. */
export const desktopSettingsQuery = queryOptions({
  queryKey: ["desktop-integration"],
  queryFn: () => readCommand(commands.desktopSettings(), describeIntegrationError),
  refetchInterval: 5000,
});

export function launchAtLoginMutation(
  client: QueryClient,
): MutationOptions<DesktopSettings, Error, boolean> {
  return {
    mutationFn: (enabled) =>
      readCommand(commands.setLaunchAtLogin(enabled), describeIntegrationError),
    scope: { id: "launch-at-login" },
    onSuccess: (settings) => {
      client.setQueryData(desktopSettingsQuery.queryKey, settings);
    },
    // Reconcile even after a transport/storage failure: the OS may have changed.
    onError: () =>
      client.invalidateQueries({ queryKey: desktopSettingsQuery.queryKey, refetchType: "all" }),
  };
}

export function useLaunchAtLogin() {
  return useMutation(launchAtLoginMutation(useQueryClient()));
}

export function useOpenNotificationSettings() {
  return useMutation({
    mutationFn: () => readCommand(commands.openNotificationSettings(), describeIntegrationError),
  });
}

/** Opens a web link from a message in the default browser. */
export function useOpenLink() {
  return useMutation({
    mutationFn: (url: string) => readCommand(commands.openLink(url), describeIntegrationError),
  });
}
