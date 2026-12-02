import { useSyncExternalStore } from "react";
import type { Size } from "../helpers/layout";

let cached: Size | null = null;

function subscribe(onChange: () => void): () => void {
  window.addEventListener("resize", onChange);
  return () => window.removeEventListener("resize", onChange);
}

function snapshot(): Size {
  if (!cached || cached.width !== window.innerWidth || cached.height !== window.innerHeight) {
    cached = { width: window.innerWidth, height: window.innerHeight };
  }
  return cached;
}

export function useViewportSize(): Size {
  return useSyncExternalStore(subscribe, snapshot);
}
