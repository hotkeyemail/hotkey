import { queryOptions } from "@tanstack/react-query";
import { commands, events } from "../tauri/generated/bindings";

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
  let timer: ReturnType<typeof setInterval> | undefined;
  const close = (): void => {
    if (timer) {
      clearInterval(timer);
    }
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
    let saved = false;
    try {
      saved = await save();
    } catch {
      saved = false;
    }
    await commands.finishUpdatePrepare(event.payload.attempt, saved).catch(() => undefined);
    timer = setInterval(() => {
      void commands
        .updateSnapshot()
        .then((state) => {
          if (state.kind !== "preparingRestart") {
            close();
          }
        })
        .catch(close);
    }, 500);
  });
  return () => {
    active = false;
    close();
    void subscription.then((unlisten) => unlisten()).catch(() => undefined);
  };
}
