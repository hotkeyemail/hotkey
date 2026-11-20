// Original artwork for Hotkey.
import { cn } from "../lib";
import type { IconProps } from "./types";

export const FlagIcon = (props: IconProps) => (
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
    <title>{props["aria-label"] ?? "flag"}</title>
    <path d="M5 2h2v20H5V2ZM8 3h11l-2.5 4.5L19 12H8V3Z" />
  </svg>
);
