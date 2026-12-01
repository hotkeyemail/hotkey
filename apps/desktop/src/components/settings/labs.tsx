import { Toggle } from "@hotkey/ui";
import { TerminalIcon as Terminal } from "@hotkey/ui/icons";
import { useUiPreferences } from "../preferences/hooks/use-ui-preferences";
import { AiInspector } from "./ai-inspector";
import { DeveloperTools } from "./developer-tools";
import { SyncInspector } from "./sync-inspector";

export function LabsSettings() {
  const app = useUiPreferences();
  return (
    <>
      <div className="settings-group">
        <h3>
          <Terminal size={14} aria-hidden="true" />
          Developer tools
        </h3>
        <div className="setting-row">
          <div>
            <strong>Performance monitors</strong>
            <p>Show local performance and connection measurements.</p>
          </div>
          <Toggle
            checked={app.developerMetrics}
            onChange={app.setDeveloperMetrics}
            label="Performance monitors"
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
        <div className="setting-row">
          <div>
            <strong>AI inspector</strong>
            <p>
              Show recent on-device model requests: timing, sizes and results, never message text.
            </p>
          </div>
          <Toggle checked={app.aiInspector} onChange={app.setAiInspector} label="AI inspector" />
        </div>
      </div>
      <p className="fine-print">
        These settings are saved and apply only to debug builds. Performance samples reset when
        monitoring stops.
      </p>
      {app.syncInspector && <SyncInspector />}
      {app.aiInspector && <AiInspector />}
      <details className="settings-details">
        <summary>Advanced developer actions</summary>
        <DeveloperTools />
      </details>
    </>
  );
}
