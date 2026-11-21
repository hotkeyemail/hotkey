import { Toggle } from "@hotkey/ui";
import { ShieldCheckIcon as ShieldCheck } from "@hotkey/ui/icons";
import { useDebugBuild } from "../../lib/preferences";
import { useUiPreferences } from "../ui-preferences";

export function PrivacySettings() {
  const debugBuild = useDebugBuild();
  const app = useUiPreferences();
  return (
    <>
      <div className="settings-callout">
        <ShieldCheck />
        <div>
          <h3>Your mail, under your control.</h3>
          <p>
            Hotkey talks to your provider directly and keeps a local copy of your mail. There is no
            Hotkey account, and no analytics or telemetry.
          </p>
        </div>
      </div>
      <div className="settings-group">
        <h3>Message content</h3>
        <p className="group-description">
          HTML messages are isolated from Hotkey. Scripts are disabled. Remote content loads over
          HTTPS and can reveal your IP address and when you read a message to its host, including
          through tracking requests. Turning content off prevents future requests; it cannot undo
          requests already made.
        </p>
        <div className="setting-row">
          <div>
            <strong>Remote images</strong>
            <p>Load images in messages, including CSS backgrounds.</p>
          </div>
          <Toggle
            checked={app.stored.values.remoteImages}
            onChange={(remoteImages) => app.update({ remoteImages })}
            label="Remote images"
          />
        </div>
        <div className="setting-row">
          <div>
            <strong>Remote styles</strong>
            <p>
              Load external stylesheets and fonts. Embedded formatting remains available when this
              is off.
            </p>
          </div>
          <Toggle
            checked={app.stored.values.remoteStyles}
            onChange={(remoteStyles) => app.update({ remoteStyles })}
            label="Remote styles"
          />
        </div>
      </div>
      <div className="settings-group">
        <h3>Sender logos</h3>
        <p className="group-description">
          Hotkey can show a company's logo next to its messages. It asks Hotkey's logo service about
          the sender's domain, for example <code>example.com</code>, and for nothing else: no
          address, name, message or account. The service can see your network address and does not
          record domains or addresses. Logos appear only for messages your provider has verified
          came from the sender's own domain. Turning this off sends no requests.
        </p>
        <div className="setting-row">
          <div>
            <strong>Show sender logos</strong>
            <p>Look up the logo of a verified sender's domain.</p>
          </div>
          <Toggle
            checked={app.stored.values.senderLogos}
            onChange={(senderLogos) => app.update({ senderLogos })}
            label="Show sender logos"
          />
        </div>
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
