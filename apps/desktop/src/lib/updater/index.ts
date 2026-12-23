import { queryOptions } from "@tanstack/react-query";
import { commands, events } from "../tauri/generated/bindings";
import { acknowledgeDrafts, monitorRestart } from "./restart";

/** React caches the single Rust snapshot; polling cannot initiate an update request. */
export const updateQuery = queryOptions({
  queryKey: ["app-update"],
  queryFn: () => commands.updateSnapshot(),
  refetchInterval: 1000,
  staleTime: 500,
});

export const updateChannelQuery = queryOptions({
  queryKey: ["app-update-channel"],
  queryFn: () => commands.updateChannel(),
});

export const UPDATE_UNAVAILABLE =
  "Updates are unavailable in this unofficial build. Install an official Hotkey build to receive updates.";

/** A native modal freezes editing before persistence is requested. Failure never exits. */
export function observeUpdateRestart(save: () => Promise<boolean>): () => void {
  let active = true;
  let modal: HTMLDialogElement | null = null;
  let stopMonitoring: (() => void) | undefined;
  const close = (): void => {
    stopMonitoring?.();
    stopMonitoring = undefined;
    modal?.close();
    modal?.remove();
    modal = null;
  };
  const subscription = events.updateRestartRequested.listen(async (event) => {
    if (!active || modal) {
      return;
    }
    modal = document.createElement("dialog");
    modal.className = "app-dialog";
    modal.textContent = "Saving drafts and waiting for sends before restarting…";
    modal.setAttribute("aria-label", "Preparing update restart");
    modal.addEventListener("cancel", (event) => event.preventDefault());
    document.body.append(modal);
    modal.showModal();
    stopMonitoring = monitorRestart(() => commands.updateSnapshot(), close);
    const dialog = modal;
    const outcome = await acknowledgeDrafts(
      event.payload.attempt,
      save,
      commands.finishUpdatePrepare,
    );
    if (outcome === "deliveryUnknown" && modal === dialog) {
      dialog.textContent = "Couldn’t confirm draft delivery. Waiting for restart status…";
    }
  });
  return () => {
    active = false;
    close();
    void subscription.then((unlisten) => unlisten()).catch(() => undefined);
  };
}
