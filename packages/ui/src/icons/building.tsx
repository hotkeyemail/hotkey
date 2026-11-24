import { cn } from "../lib";
import type { IconProps } from "./types";

export const BuildingIcon = (props: IconProps) => (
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
    <title>{props["aria-label"] ?? "building"}</title>
    <path d="M21 19H23V21H1V19H3V4C3 3.44772 3.44772 3 4 3H14C14.5523 3 15 3.44772 15 4V19H17V9H20C20.5523 9 21 9.44772 21 10V19ZM7 11V13H11V11H7ZM7 7V9H11V7H7Z" />
  </svg>
);
