// Original artwork for Hotkey.
import { cn } from "../lib";
import type { IconProps } from "./types";

export const UsersIcon = (props: IconProps) => (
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
    <title>{props["aria-label"] ?? "users"}</title>
    <circle cx="9" cy="8" r="4" />
    <path d="M2 21c0-3.9 3.1-7 7-7s7 3.1 7 7H2Z" />
    <path d="M16.5 4.2a4 4 0 0 1 0 7.6 4 4 0 0 0 0-7.6ZM18 14.2c2.9.8 5 3.4 5 6.8h-4c0-2.5-.4-4.8-1-6.8Z" />
  </svg>
);
