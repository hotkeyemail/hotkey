// Original artwork for Hotkey.
import { cn } from "../lib";
import type { IconProps } from "./types";

export const BellIcon = (props: IconProps) => (
  <svg
    {...props}
    aria-hidden={props["aria-label"] ? undefined : true}
    width={props.size ?? 16}
    height={props.size ?? 16}
    className={cn("h-4 w-4", props.className)}
    xmlns="http://www.w3.org/2000/svg"
    viewBox="0 0 24 24"
    fill="currentColor"
  >
    <title>{props["aria-label"] ?? "bell"}</title>
    <path d="M12 2a1.5 1.5 0 0 1 1.5 1.5v.7a6.5 6.5 0 0 1 5 6.3V15l2 3v1H3.5v-1l2-3v-4.5a6.5 6.5 0 0 1 5-6.3v-.7A1.5 1.5 0 0 1 12 2ZM9.5 20h5a2.5 2.5 0 0 1-5 0Z" />
  </svg>
);
