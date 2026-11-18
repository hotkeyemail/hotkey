import { Button } from "@hotkey/ui";
import { useEffect, useRef, useState } from "react";
import { describeDeveloperError, describeTransportError } from "../lib/error";
import { commands } from "../lib/tauri/generated/bindings";

export function DeveloperTools() {
  const [busy, setBusy] = useState(false);
  const [result, setResult] = useState("");
  const [toolsNotice, setToolsNotice] = useState("");
  const active = useRef(true);
  useEffect(() => {
    active.current = true;
    return () => {
      active.current = false;
    };
  }, []);
  async function benchmark() {
    setBusy(true);
    setResult("Measuring 20 sequential round trips…");
    try {
      const samples: number[] = [];
      for (let index = 0; index < 20 && active.current; index++) {
        const start = performance.now();
        await commands.bridgePing();
        samples.push(performance.now() - start);
      }
      if (!active.current) {
        return;
      }
      samples.sort((a, b) => a - b);
      setResult(
        `20 round trips · median ${((samples[9] + samples[10]) / 2).toFixed(2)} ms · p95 ${samples[18].toFixed(2)} ms`,
      );
    } catch {
      if (active.current) {
        setResult("Bridge measurement failed. Try again in the desktop app.");
      }
    } finally {
      if (active.current) {
        setBusy(false);
      }
    }
  }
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
          <strong>Bridge performance</strong>
          <p>
            Measure JavaScript → Rust → JavaScript latency with 20 empty, sequential requests.
            Includes scheduling overhead; no mail is accessed.
          </p>
          {result && <p role="status">{result}</p>}
        </div>
        <Button variant="outline" size="sm" disabled={busy} onClick={() => void benchmark()}>
          {busy ? "Measuring…" : "Run benchmark"}
        </Button>
      </div>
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
