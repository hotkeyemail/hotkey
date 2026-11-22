import { Button, Toggle } from "@hotkey/ui";
import { useQuery } from "@tanstack/react-query";
import {
  desktopSettingsQuery,
  useLaunchAtLogin,
  useOpenNotificationSettings,
  useSendTestNotification,
} from "../../lib/desktop-integration";
import { describeError } from "../../lib/error";
import type { DesktopSettings_Serialize as DesktopSettings } from "../../lib/tauri/generated/bindings";
import { useUiPreferences } from "../ui-preferences";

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
        <h3>Startup</h3>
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
        <h3>Notifications</h3>
        <div className="setting-row">
          <div>
            <strong>New mail notifications</strong>
            <p>
              Show an alert for new unread Inbox mail while Hotkey is running, including in the
              background. One message shows its sender and subject, and clicking it opens the
              conversation. Several messages are counted and open the Inbox. Message text is never
              shown.
            </p>
          </div>
          <Toggle
            checked={app.stored.values.mailNotifications}
            onChange={(mailNotifications) => app.update({ mailNotifications })}
            label="New mail notifications"
          />
        </div>
        <p className="fine-print">
          System settings control whether alerts appear, and Hotkey cannot read that permission, so
          send a test alert to check. Alerts can stay in the system's notification history and on
          the lock screen. At most one alert is shown a minute. Initial downloads and older mail do
          not trigger alerts, and alerts stop when Hotkey quits.
        </p>
        <Button
          variant="outline"
          disabled={notificationSettings.isPending}
          onClick={() => notificationSettings.mutate()}
        >
          Open system notification settings
        </Button>
        <Button
          variant="outline"
          disabled={testNotification.isPending}
          onClick={() => testNotification.mutate()}
        >
          Send a test alert
        </Button>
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
