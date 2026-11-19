import { ShieldCheckIcon as ShieldCheck } from "@hotkey/ui/icons";
import { useDebugBuild } from "../../lib/preferences";

export function PrivacySettings() {
  const debugBuild = useDebugBuild();
  return (
    <>
      <div className="settings-callout">
        <ShieldCheck />
        <div>
          <h3>Your mail stays on your device.</h3>
          <p>
            Hotkey talks to your provider directly and keeps a local copy of your mail. There is no
            Hotkey account, and no analytics or telemetry.
          </p>
        </div>
      </div>
      <div className="settings-group">
        <h3>Message content</h3>
        <p className="group-description">
          Messages are shown as plain text. Scripts and remote images are never loaded, and Hotkey
          has no AI features.
        </p>
      </div>
      <div className="settings-group">
        <h3>Credentials</h3>
        <p className="group-description">
          {debugBuild
            ? "This is a debug build. Sign-in credentials are kept in private, unencrypted files in the app data folder, so rebuilding does not prompt for your login password. Set HOTKEY_DEV_KEYCHAIN=1 to use the system credential store. Use development accounts only."
            : "Sign-in credentials are kept in your system's credential store, not in Hotkey's own files."}
        </p>
      </div>
    </>
  );
}
