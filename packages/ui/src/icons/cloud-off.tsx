import { cn } from "../lib";
import type { IconProps } from "./types";

export const CloudOffIcon = (props: IconProps) => (
  <svg
    {...props}
    aria-hidden={props["aria-label"] ? undefined : true}
    width={props.size ?? 16}
    height={props.size ?? 16}
    className={cn("h-4 w-4", props.className)}
    xmlns="http://www.w3.org/2000/svg"
    viewBox="0 0 24 24"
    fill="none"
    stroke="currentColor"
    strokeWidth="1.8"
    strokeLinecap="round"
    strokeLinejoin="round"
  >
    <path d="m3 3 18 18M9.5 6.1A6 6 0 0 1 18 11h.5a3.5 3.5 0 0 1 1.1 6.8M6.7 8.7A4.75 4.75 0 0 0 7 18h11" />
  </svg>
);
