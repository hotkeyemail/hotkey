// Original artwork for Hotkey.
import { cn } from "../lib";
import type { IconProps } from "./types";

export const MessagesIcon = (props: IconProps) => (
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
    <title>{props["aria-label"] ?? "messages"}</title>
    <path d="M3 4h12a1 1 0 0 1 1 1v7a1 1 0 0 1-1 1H8l-4 3.5V13H3a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1Z" />
    <path d="M18 8h3a1 1 0 0 1 1 1v7a1 1 0 0 1-1 1h-1v3l-3.5-3H11a1 1 0 0 1-1-1v-1.5h5a3 3 0 0 0 3-3V8Z" />
  </svg>
);
