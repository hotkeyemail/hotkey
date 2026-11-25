import { useQueryClient } from "@tanstack/react-query";
import { useEffect, useState } from "react";
import { RELOADED_NOTICE_MILLISECONDS, reloadConfig } from "../../../lib/config-files";

/**
 * Takes in an edit made to either file while the window was in the background, when it
 * regains focus. Rust compares bounded file contents as well as metadata and only parses
 * what changed. Returns the message to announce, which clears itself.
 */
export function useReloadConfigOnFocus(): string | null {
  const queryClient = useQueryClient();
  const [notice, setNotice] = useState<string | null>(null);
  useEffect(() => {
    let running = false;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const reload = async () => {
      if (running || document.visibilityState === "hidden") {
        return;
      }
      running = true;
      try {
        const message = await reloadConfig(queryClient);
        if (message !== null) {
          setNotice(message);
          clearTimeout(timer);
          timer = setTimeout(() => setNotice(null), RELOADED_NOTICE_MILLISECONDS);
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
      clearTimeout(timer);
    };
  }, [queryClient]);
  return notice;
}
