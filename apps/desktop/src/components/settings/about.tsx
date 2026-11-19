import { Button } from "@hotkey/ui";
import { ArrowUpRightIcon as ArrowUpRight } from "@hotkey/ui/icons";
import { useQuery } from "@tanstack/react-query";
import appIcon from "../../../src-tauri/icons/icon.png";
import { appInfoQuery } from "../../lib/preferences";
import { useUiPreferences } from "../ui-preferences";

export function AboutSettings() {
  const app = useUiPreferences();
  const info = useQuery(appInfoQuery);
  return (
    <>
      <div className="about-identity">
        <img src={appIcon} alt="" width={64} height={64} />
        <h3>Hotkey</h3>
        {info.data && <span className="version-pill">{info.data.version} · alpha</span>}
        <p>The email client for what's next.</p>
      </div>
      <div className="settings-group about-facts">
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
        A keyboard-driven email client for technical people and developers. Hotkey connects directly
        to Gmail and keeps downloaded mail, search and drafts available offline. Sending and queued
        changes resume when connected. No Hotkey account is required.
      </p>
      <p className="fine-print">
        Early alpha. Multiple accounts, conversations, attachments and HTML reading are available.
        Undo send holds a message before delivery; it cannot recall delivered mail. AI and public
        extensions are planned. Accessibility, native message isolation and performance acceptance
        checks remain open.
      </p>
      <Button variant="outline" onClick={() => app.setOverlay("shortcuts")}>
        Explore keyboard shortcuts
        <ArrowUpRight />
      </Button>
    </>
  );
}
