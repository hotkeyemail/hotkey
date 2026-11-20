// Original artwork for Hotkey.
import { cn } from "../lib";
import type { IconProps } from "./types";

export const TagIcon = (props: IconProps) => (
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
    <title>{props["aria-label"] ?? "tag"}</title>
    <path
      fillRule="evenodd"
      d="M2 12.6V4a2 2 0 0 1 2-2h8.6a2 2 0 0 1 1.4.6l8 8a2 2 0 0 1 0 2.8l-8.6 8.6a2 2 0 0 1-2.8 0l-8-8A2 2 0 0 1 2 12.6ZM7.5 9a1.5 1.5 0 1 0 0-3 1.5 1.5 0 0 0 0 3Z"
    />
  </svg>
);
