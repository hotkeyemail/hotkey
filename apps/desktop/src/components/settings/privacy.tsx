import { LockIcon as Lock, ShieldCheckIcon as ShieldCheck } from "@hotkey/ui/icons";

export function PrivacySettings() {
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
