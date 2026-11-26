import {
  Button,
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
  Toggle,
} from "@hotkey/ui";
import { RefreshCwIcon } from "@hotkey/ui/icons";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { commands } from "../../lib/tauri/generated/bindings";
import { UPDATE_UNAVAILABLE, updateChannelQuery, updateQuery } from "../../lib/updater";
import { useUiPreferences } from "../preferences/hooks/use-ui-preferences";

export function UpdateStatus() {
  const status = useQuery(updateQuery);
  const client = useQueryClient();
  const state = status.data;
  const [transportFailed, setTransportFailed] = useState(false);
  const run = async (action: "check" | "download" | "restart" = "check"): Promise<void> => {
    setTransportFailed(false);
    try {
      if (action === "restart") {
        await commands.restartToUpdate();
      } else if (action === "download") {
        await commands.downloadUpdate();
      } else {
        await commands.checkForUpdates();
      }
    } catch {
      setTransportFailed(true);
    } finally {
      await client.invalidateQueries(updateQuery);
    }
  };
  if (!state || status.isError) {
    return <p>Update status is unavailable. Try again shortly.</p>;
  }
  return (
    <div aria-live="polite">
      {transportFailed && <p>Could not request the update. Please retry.</p>}
      {state.kind === "unavailable" && <p>{UPDATE_UNAVAILABLE}</p>}
      {state.kind === "channelRecoveryRequired" && (
        <p>
          The update channel could not be confirmed. Restart Hotkey before checking for updates
          again.
        </p>
      )}
      {state.kind === "installRecoveryRequired" && (
        <>
          <p>
            Hotkey could not restore the previous app. Keep this app open until you restore the
            recovery copy or reinstall a verified official build.
          </p>
          <p>
            Recovery copy: <code style={{ overflowWrap: "anywhere" }}>{state.previousApp}</code>
          </p>
          <p>
            Restore this copy to the original installation location before relaunching. Your local
            mail stays in its existing data folder.
          </p>
        </>
      )}
      {state.kind === "idle" && <p>Hotkey is up to date.</p>}
      {state.kind === "checking" && <p>Checking for updates…</p>}
      {state.kind === "downloading" && (
        <p>Downloading update… {Math.round(Number(state.received) / 1024)} KB</p>
      )}
      {(state.kind === "available" || state.kind === "ready") && (
        <>
          <p>
            Hotkey {state.version} {state.kind === "ready" ? "is downloaded." : "is available."}
          </p>
          <p style={{ whiteSpace: "pre-wrap", overflowWrap: "anywhere" }}>{state.notes}</p>
          {state.kind === "available" && (
            <Button onClick={() => void run("download")}>Download update</Button>
          )}
          {state.kind === "ready" && <p>Restart saves drafts and waits for sends.</p>}
        </>
      )}
      {state.kind === "failed" && (
        <p>Could not check or download the update. Your mail is still available.</p>
      )}
      {state.kind === "ready" && (
        <Button onClick={() => void run("restart")}>Restart to update</Button>
      )}
      {state.kind === "preparingRestart" && <p>Saving drafts and waiting for sends…</p>}
      {state.kind === "restartBlocked" && (
        <>
          <p>Restart blocked. Save your draft and resolve failed or uncertain sends, then retry.</p>
          <Button onClick={() => void run("restart")}>Retry restart</Button>
        </>
      )}
      {![
        "unavailable",
        "checking",
        "downloading",
        "preparingRestart",
        "channelRecoveryRequired",
        "installRecoveryRequired",
      ].includes(state.kind) && (
        <Button variant="outline" onClick={() => void run()}>
          {state.kind === "failed" ? "Retry" : "Check for updates"}
        </Button>
      )}
    </div>
  );
}

export function UpdateSettings() {
  const app = useUiPreferences();
  const client = useQueryClient();
  const channel = useQuery(updateChannelQuery);
  const changeChannel = useMutation({
    mutationFn: async (next: "stable" | "nightly") => {
      const result = await commands.setUpdateChannel(next);
      if (result.status === "error") {
        throw new Error("Could not save the update channel. Please retry.");
      }
      await commands.checkForUpdates();
    },
    onSettled: async () => {
      await client.invalidateQueries(updateChannelQuery);
      await client.invalidateQueries(updateQuery);
    },
  });
  const status = useQuery(updateQuery);
  return (
    <div className="settings-group">
      <h3>
        <RefreshCwIcon size={14} aria-hidden="true" />
        Updates
      </h3>
      <UpdateStatus />
      {status.data && status.data.kind !== "unavailable" && channel.data && (
        <div className="setting-row">
          <div>
            <strong>Update channel</strong>
            <p>Returning to stable waits for a newer stable release. Hotkey never downgrades.</p>
          </div>
          <Select
            value={channel.data}
            disabled={
              changeChannel.isPending ||
              status.data.kind === "preparingRestart" ||
              status.data.kind === "channelRecoveryRequired" ||
              status.data.kind === "installRecoveryRequired"
            }
            onValueChange={(value) => {
              if (value === "stable" || value === "nightly") {
                changeChannel.mutate(value);
              }
            }}
          >
            <SelectTrigger aria-label="Update channel">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              <SelectItem value="stable">Stable</SelectItem>
              <SelectItem value="nightly">Nightly</SelectItem>
            </SelectContent>
          </Select>
        </div>
      )}
      {changeChannel.isError && (
        <p role="status">Could not save the update channel. Please retry.</p>
      )}
      {status.data && status.data.kind !== "unavailable" && (
        <div className="setting-row">
          <div>
            <strong>Download updates automatically</strong>
            <p>Check daily and download silently. Restart always requires your confirmation.</p>
          </div>
          <Toggle
            label="Download updates automatically"
            checked={app.stored.values.automaticUpdateDownloads}
            onChange={(automaticUpdateDownloads) => app.update({ automaticUpdateDownloads })}
          />
        </div>
      )}
    </div>
  );
}

/** Quiet version-adjacent disclosure; no indicator when current or unofficial. */
export function UpdateIndicator() {
  const status = useQuery(updateQuery);
  const kind = status.data?.kind;
  if (!kind || kind === "idle" || kind === "unavailable") {
    return null;
  }
  return (
    <details className="update-indicator">
      <summary aria-label="Update status">
        {kind === "ready"
          ? "↑"
          : kind === "failed" ||
              kind === "channelRecoveryRequired" ||
              kind === "installRecoveryRequired"
            ? "!"
            : "⋯"}
      </summary>
      <UpdateStatus />
    </details>
  );
}
