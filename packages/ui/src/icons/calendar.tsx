import { cn } from "../lib";
import type { IconProps } from "./types";

export const CalendarIcon = (props: IconProps) => (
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
    <title>{props["aria-label"] ?? "calendar"}</title>
    <path d="M7 2H9V4H15V2H17V4H21V21H3V4H7V2ZM5 10V19H19V10H5ZM5 8H19V6H5V8Z" />
  </svg>
);
