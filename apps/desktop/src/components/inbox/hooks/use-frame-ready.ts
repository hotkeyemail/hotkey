import { useCallback, useEffect, useRef } from "react";

/**
 * Reports through `onReadyChange` whether the frame's current document has loaded and reported
 * its height, in either order. A replacement document starts again, and the frame stops being
 * ready when it is replaced or unmounted. Returns what to call as each step happens.
 */
export function useFrameReady(
  onReadyChange: ((ready: boolean) => void) | undefined,
  document: string,
): (step: "loaded" | "sized") => void {
  const callback = useRef(onReadyChange);
  callback.current = onReadyChange;
  const progress = useRef({ loaded: false, sized: false, ready: false });
  // biome-ignore lint/correctness/useExhaustiveDependencies: a new document is a new frame to wait for.
  useEffect(() => {
    progress.current = { loaded: false, sized: false, ready: false };
    return () => {
      if (progress.current.ready) {
        callback.current?.(false);
      }
    };
  }, [document]);
  return useCallback((step) => {
    progress.current[step] = true;
    const { loaded, sized, ready } = progress.current;
    if (loaded && sized && !ready) {
      progress.current.ready = true;
      callback.current?.(true);
    }
  }, []);
}
