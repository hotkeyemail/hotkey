import { Button } from "@hotkey/ui";
import { useEffect, useRef, useState } from "react";
import { describeDeveloperError, describeTransportError } from "../../lib/error";
import { commands } from "../../lib/tauri/generated/bindings";

export function DeveloperTools() {
  const [toolsNotice, setToolsNotice] = useState("");
  const active = useRef(true);
  useEffect(() => {
    active.current = true;
    return () => {
      active.current = false;
    };
  }, []);
  async function openTools() {
    try {
      const response = await commands.openDeveloperTools();
      if (active.current) {
        setToolsNotice(
          response.status === "ok"
            ? "Developer tools requested."
            : describeDeveloperError(response.error),
        );
      }
    } catch {
      if (active.current) {
        setToolsNotice(describeTransportError());
      }
    }
  }
  return (
    <div className="settings-group">
      <h3>Developer actions</h3>
      <div className="setting-row">
        <div>
          <strong>Open developer tools</strong>
          <p>
            Inspect the app’s webview, console, and network activity. Available in debug builds.
          </p>
          {toolsNotice && <p role="status">{toolsNotice}</p>}
        </div>
        <Button variant="outline" size="sm" onClick={() => void openTools()}>
          Open tools
        </Button>
      </div>
    </div>
  );
}
