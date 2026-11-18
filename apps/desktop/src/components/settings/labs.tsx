import { Toggle } from "@hotkey/ui";
import { DeveloperTools } from "../developer-tools";
import { SyncInspector } from "../sync-inspector";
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
        <div className="setting-row">
          <div>
            <strong>Sync inspector</strong>
            <p>Show live account and worker state reported by Rust.</p>
          </div>
          <Toggle
            checked={app.syncInspector}
            onChange={app.setSyncInspector}
            label="Sync inspector"
          />
        </div>
      </div>
      <p className="fine-print">These toggles reset when you quit Hotkey.</p>
      {app.syncInspector && <SyncInspector />}
      <DeveloperTools />
    </>
  );
}
