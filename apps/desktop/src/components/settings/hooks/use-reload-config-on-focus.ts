import { useQueryClient } from "@tanstack/react-query";
import { useEffect } from "react";
import { reloadConfig } from "../../../lib/config-files";
import { appToasts } from "../../../lib/toasts";

/** How long the "reloaded" message stays before it goes away on its own. */
const RELOADED_NOTICE_MILLISECONDS = 5000;

/**
 * Takes in an edit made to either file while the window was in the background, when it
 * regains focus. Rust compares bounded file contents as well as metadata and only parses
 * what changed.
 */
export function useReloadConfigOnFocus(): void {
  const queryClient = useQueryClient();
  useEffect(() => {
    let running = false;
    const reload = async () => {
      if (running || document.visibilityState === "hidden") {
        return;
      }
      running = true;
      try {
        const message = await reloadConfig(queryClient);
        if (message !== null) {
          appToasts.add({
            id: "config-reload",
            title: message,
            timeout: RELOADED_NOTICE_MILLISECONDS,
            data: { icon: "reload" },
          });
        }
      } catch {
        // Nothing was taken in; the next time the window gains focus tries again.
      } finally {
        running = false;
      }
    };
    window.addEventListener("focus", reload);
    document.addEventListener("visibilitychange", reload);
    return () => {
      window.removeEventListener("focus", reload);
      document.removeEventListener("visibilitychange", reload);
    };
  }, [queryClient]);
}
