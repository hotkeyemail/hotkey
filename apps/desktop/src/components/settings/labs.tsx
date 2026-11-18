import { Toggle } from "@hotkey/ui";
import { DeveloperTools } from "../developer-tools";
import { useUiPreferences } from "../ui-preferences";

export function LabsSettings() {
  const app = useUiPreferences();
  return (
    <>
      <div className="settings-group">
        <h3>Developer tools</h3>
        <div className="setting-row">
          <div>
            <strong>Performance metrics</strong>
            <p>
              Show live UI frame rate and average frame time in the reader footer. Measured locally;
              no data is sent.
            </p>
          </div>
          <Toggle
            checked={app.developerMetrics}
            onChange={app.setDeveloperMetrics}
            label="Performance metrics"
          />
        </div>
      </div>
      <p className="fine-print">
        Off by default. Applies to this session and resets when you quit. Frame timing describes the
        UI only, not engine or provider performance.
      </p>
      <DeveloperTools />
    </>
  );
}
