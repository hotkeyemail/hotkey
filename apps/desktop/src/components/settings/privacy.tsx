import { Toggle } from "@hotkey/ui";
import {
  LockIcon as Lock,
  ShieldCheckIcon as ShieldCheck,
  UserRoundIcon as UserRound,
} from "@hotkey/ui/icons";
import { useUiPreferences } from "../preferences/hooks/use-ui-preferences";
import { useDebugBuild } from "../shell/hooks/use-debug-build";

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
        <h3>
          <ShieldCheck size={14} aria-hidden="true" />
          Message content
        </h3>
        <p className="group-description">
          Remote content can reveal your IP address, show when you read mail, and make tracking
          requests. Scripts are disabled.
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
            <p>Load external formatting; keep embedded styles when disabled.</p>
          </div>
          <Toggle
            checked={app.stored.values.remoteStyles}
            onChange={(remoteStyles) => app.update({ remoteStyles })}
            label="Remote styles"
          />
        </div>
      </div>
      <div className="settings-group">
        <h3>
          <UserRound size={14} aria-hidden="true" />
          Sender logos
        </h3>
        <div className="setting-row">
          <div>
            <strong>Show sender logos</strong>
            <p>Look up the logo of each sender's domain.</p>
          </div>
          <Toggle
            checked={app.stored.values.senderLogos}
            onChange={(senderLogos) => app.update({ senderLogos })}
            label="Show sender logos"
          />
        </div>
        <details className="settings-details">
          <summary>How logo lookup works</summary>
          <p className="group-description">
            Hotkey can show a company's logo next to its messages. It asks Hotkey's logo service
            about the sender's domain, for example <code>example.com</code>, and for nothing else:
            no address, name, message or account. The service can see your network address and does
            not record domains or addresses. The service only returns a logo for domains that
            publish an enforcing DMARC policy. Turning this off sends no requests.
          </p>
        </details>
      </div>
      <div className="settings-group">
        <h3>
          <Lock size={14} aria-hidden="true" />
          Credentials
        </h3>
        <p className="group-description">
          {debugBuild
            ? "Debug build: credentials are stored unencrypted by default on this device. Use development accounts only."
            : "Sign-in credentials are kept in your system's credential store, not in Hotkey's own files."}
        </p>
        {debugBuild && (
          <details className="settings-details">
            <summary>Credential storage options</summary>
            <p className="fine-print">
              Debug builds keep credentials in private files in the app data folder to avoid
              password prompts after rebuilding. Set HOTKEY_DEV_KEYCHAIN=1 to use the system
              credential store.
            </p>
          </details>
        )}
      </div>
    </>
  );
}
