import { Button } from "@hotkey/ui";
import { ArrowUpRightIcon as ArrowUpRight } from "@hotkey/ui/icons";
import { useQuery } from "@tanstack/react-query";
import appIcon from "../../../src-tauri/icons/icon.png";
import { appInfoQuery } from "../../lib/preferences";
import { useUiPreferences } from "../preferences/hooks/use-ui-preferences";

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
      <p className="fine-print">
        Connect directly to Gmail and keep your mail, search and drafts available offline. No Hotkey
        account required.
      </p>
      <p className="fine-print">
        Early alpha. Multiple accounts, conversations, attachments and HTML reading are available.
        Undo send cannot recall delivered mail; accessibility, native message isolation and
        performance acceptance checks remain open.
      </p>
      <Button variant="outline" onClick={() => app.setOverlay("shortcuts")}>
        Explore keyboard shortcuts
        <ArrowUpRight />
      </Button>
    </>
  );
}
