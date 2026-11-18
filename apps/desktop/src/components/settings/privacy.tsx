import { Toggle } from "@hotkey/ui";
import { LockIcon as Lock, ShieldCheckIcon as ShieldCheck } from "@hotkey/ui/icons";
import { useUiPreferences } from "../ui-preferences";

export function PrivacySettings() {
  const { showSenderIcons, setShowSenderIcons } = useUiPreferences();
  return (
    <>
      <div className="settings-callout">
        <ShieldCheck />
        <div>
          <h3>Private starts with local.</h3>
          <p>
            This demo uses synthetic messages. No provider is connected and no email data is sent to
            a service.
          </p>
        </div>
      </div>
      <div className="settings-group">
        <h3>Sender icons</h3>
        <div className="setting-row">
          <div>
            <strong>Show sender icons</strong>
            <p>
              Display brand icons for senders. Hotkey asks Google's favicon service for each
              sender's domain, so Google learns which domains you receive mail from. Turn this off
              to keep sender domains local.
            </p>
          </div>
          <Toggle
            checked={showSenderIcons}
            onChange={setShowSenderIcons}
            label="Show sender icons"
          />
        </div>
      </div>
      <div className="settings-group">
        <h3>Safe defaults</h3>
        {[
          ["Remote images", "Blocked", "External resources are not loaded."],
          ["Email scripts", "Disabled", "Only plain-text messages are shown."],
          ["AI features", "Off", "Core workflows do not depend on AI."],
          ["Telemetry", "Not implemented", "No analytics service is connected."],
        ].map(([label, state, note]) => (
          <div className="setting-row" key={label}>
            <div>
              <strong>{label}</strong>
              <p>{note}</p>
            </div>
            <span className="locked-value">
              <Lock size={12} />
              {state}
            </span>
          </div>
        ))}
      </div>
      <p className="fine-print">
        These reflect this build’s behavior. Configurable provider privacy controls and credential
        storage are future work.
      </p>
    </>
  );
}
