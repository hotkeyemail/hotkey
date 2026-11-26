import { Button, Toggle } from "@hotkey/ui";
import { BellIcon as Bell, MonitorIcon as Monitor } from "@hotkey/ui/icons";
import { useQuery } from "@tanstack/react-query";
import { desktopSettingsQuery } from "../../lib/desktop-integration";
import { describeError } from "../../lib/error";
import type { DesktopSettings_Serialize as DesktopSettings } from "../../lib/tauri/generated/bindings";
import { useUiPreferences } from "../preferences/hooks/use-ui-preferences";
import { useLaunchAtLogin } from "./hooks/use-launch-at-login";
import { useOpenNotificationSettings } from "./hooks/use-open-notification-settings";
import { useSendTestNotification } from "./hooks/use-send-test-notification";

const notificationProblemText = {
  queueUnavailable: "New mail alerts could not read a local mailbox. Hotkey will check again.",
  preparationFailed: "The latest alert could not be prepared. Delivery is unconfirmed.",
  limitReached:
    "Hotkey is tracking as many alerts as it can this session, so alerts are paused. Clicking an alert or restarting Hotkey resumes them.",
} satisfies Record<NonNullable<DesktopSettings["notificationProblem"]>, string>;

export function DesktopIntegrationSettings() {
  const app = useUiPreferences();
  const settings = useQuery(desktopSettingsQuery);
  const launch = useLaunchAtLogin();
  const notificationSettings = useOpenNotificationSettings();
  const testNotification = useSendTestNotification();
  const native = settings.data;
  return (
    <>
      <div className="settings-group">
        <h3>
          <Monitor size={14} aria-hidden="true" />
          Startup
        </h3>
        {settings.isPending && <p role="status">Reading the system setting…</p>}
        {settings.isError && (
          <div role="alert">
            <p>{describeError(settings.error)}</p>
            <Button variant="outline" onClick={() => void settings.refetch()}>
              Refresh system setting
            </Button>
          </div>
        )}
        {native && (
          <>
            <div className="setting-row">
              <div>
                <strong>Launch at login</strong>
                <p>Open Hotkey when you sign in. macOS saves this setting.</p>
              </div>
              <Toggle
                checked={native.launchAtLogin !== "disabled"}
                disabled={
                  launch.isPending ||
                  (native.launchAtLogin === "disabled" && !native.canRegisterLogin)
                }
                onChange={(enabled) => launch.mutate(enabled)}
                label="Launch at login"
              />
            </div>
            {!native.canRegisterLogin && (
              <p className="fine-print">
                Use an installed copy in Applications to enable launch at login.
              </p>
            )}
            {native.launchAtLogin === "needsRepair" && (
              <div role="status">
                <p>The existing registration points to another app location or is unreadable.</p>
                <Button
                  variant="outline"
                  disabled={launch.isPending || !native.canRegisterLogin}
                  onClick={() => launch.mutate(true)}
                >
                  Update registration
                </Button>
              </div>
            )}
          </>
        )}
        {launch.isPending && <p role="status">Updating the system setting…</p>}
        {launch.isError && <p role="alert">{describeError(launch.error)}</p>}
      </div>
      <div className="settings-group">
        <h3>
          <Bell size={14} aria-hidden="true" />
          Notifications
        </h3>
        <div className="setting-row">
          <div>
            <strong>New mail notifications</strong>
            <p>Show alerts for new Inbox mail while Hotkey is running.</p>
          </div>
          <Toggle
            checked={app.stored.values.mailNotifications}
            onChange={(mailNotifications) => app.update({ mailNotifications })}
            label="New mail notifications"
          />
        </div>
        <details className="settings-details">
          <summary>Notification help</summary>
          <p className="fine-print">
            Alerts show sender and subject and may appear on your lock screen. Click an alert to
            open the conversation, or the Inbox for grouped mail. Message text is never shown.
            Alerts are limited to one per minute and exclude older mail and initial downloads.
          </p>
          <p className="fine-print">
            Your system controls notification permission. Send a test to check delivery.
          </p>
          <div className="settings-actions">
            <Button
              variant="outline"
              disabled={notificationSettings.isPending}
              onClick={() => notificationSettings.mutate()}
            >
              System settings
            </Button>
            <Button
              variant="outline"
              disabled={testNotification.isPending}
              onClick={() => testNotification.mutate()}
            >
              Send test alert
            </Button>
          </div>
        </details>
        {testNotification.isSuccess && (
          <p role="status">
            Test alert requested. If you did not see it, open the system notification settings.
          </p>
        )}
        {testNotification.isError && <p role="alert">{describeError(testNotification.error)}</p>}
        {notificationSettings.isError && (
          <p role="alert">{describeError(notificationSettings.error)}</p>
        )}
        {native?.notificationProblem && (
          <p role="alert">{notificationProblemText[native.notificationProblem]}</p>
        )}
      </div>
    </>
  );
}
