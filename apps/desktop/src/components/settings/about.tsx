import { Button } from "@hotkey/ui";
import { ArrowUpRightIcon as ArrowUpRight } from "@hotkey/ui/icons";
import { useUiPreferences } from "../ui-preferences";

export function AboutSettings() {
  const app = useUiPreferences();
  return (
    <>
      <div className="about-identity">
        <span className="about-mark">H</span>
        <h3>hotkey</h3>
        <span className="demo-pill">0.0.0 · alpha</span>
        <p>A fast, keyboard-driven home for your email.</p>
      </div>
      <div className="settings-group">
        <div className="setting-row">
          <strong>Desktop framework</strong>
          <span className="value-tag">Tauri</span>
        </div>
        <div className="setting-row">
          <strong>Application engine</strong>
          <span className="value-tag">Rust</span>
        </div>
        <div className="setting-row">
          <strong>Interface</strong>
          <span className="value-tag">React + TypeScript</span>
        </div>
      </div>
      <p className="fine-print">
        An early local-first scaffold. Provider connections, durable drafts, sending, and production
        acceptance checks are still ahead.
      </p>
      <Button variant="outline" onClick={() => app.setOverlay("shortcuts")}>
        Explore keyboard shortcuts
        <ArrowUpRight />
      </Button>
    </>
  );
}
