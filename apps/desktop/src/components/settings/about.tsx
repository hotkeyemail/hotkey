import { Button } from "@hotkey/ui";
import { ArrowUpRightIcon as ArrowUpRight } from "@hotkey/ui/icons";
import { useQuery } from "@tanstack/react-query";
import { appInfoQuery } from "../../lib/preferences";
import { useUiPreferences } from "../ui-preferences";

export function AboutSettings() {
  const app = useUiPreferences();
  const info = useQuery(appInfoQuery);
  return (
    <>
      <div className="about-identity">
        <span className="about-mark">H</span>
        <h3>hotkey</h3>
        {info.data && <span className="version-pill">{info.data.version} · alpha</span>}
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
        An early alpha. Hotkey connects to Gmail, syncs your mail to this device, sends with undo
        and keeps drafts. It has not yet passed the production acceptance checks for accessibility,
        message rendering and performance.
      </p>
      <Button variant="outline" onClick={() => app.setOverlay("shortcuts")}>
        Explore keyboard shortcuts
        <ArrowUpRight />
      </Button>
    </>
  );
}
