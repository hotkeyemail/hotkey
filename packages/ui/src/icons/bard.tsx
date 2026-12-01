import { cn } from "../lib";
import type { IconProps } from "./types";

export const BardIcon = (props: IconProps) => (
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
    <title>{props["aria-label"] ?? "bard"}</title>
    <path d="M12 2C12.4 7.6 16.4 11.6 22 12C16.4 12.4 12.4 16.4 12 22C11.6 16.4 7.6 12.4 2 12C7.6 11.6 11.6 7.6 12 2Z" />
  </svg>
);
