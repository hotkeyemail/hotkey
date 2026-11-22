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
  events,
  type OpenTarget,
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

/**
 * Shows one alert on request. The system's permission cannot be read on desktop, so seeing
 * the alert is how a person confirms that alerts reach them.
 */
export function useSendTestNotification() {
  return useMutation({
    mutationFn: () => readCommand(commands.sendTestNotification(), describeIntegrationError),
  });
}

/**
 * The address that shows what a clicked alert is about. It replaces the whole search, so
 * a filter or search left on screen cannot hide the conversation: a single message
 * selects its conversation in the merged Inbox, anything else lands on the Inbox.
 */
export function notificationSearch(target: OpenTarget) {
  const inbox = { unified: "inbox" } as const;
  return target.kind === "conversation"
    ? { ...inbox, account: target.accountId, thread: target.threadId }
    : inbox;
}

/** Calls `open` when the person clicks an alert. Returns the cleanup. */
export function observeNotificationOpened(open: (target: OpenTarget) => void): () => void {
  let active = true;
  const subscription = events.notificationOpened.listen(({ payload }) => {
    if (active) {
      open(payload.target);
    }
  });
  // A failed registration leaves clicks unobserved but must not escape as an unhandled
  // rejection while the layout stays mounted.
  subscription.catch(() => undefined);
  return () => {
    active = false;
    void subscription.then((unlisten) => unlisten()).catch(() => undefined);
  };
}

/** Opens a web link from a message in the default browser. */
export function useOpenLink() {
  return useMutation({
    mutationFn: (url: string) => readCommand(commands.openLink(url), describeIntegrationError),
  });
}
