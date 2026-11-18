import { cn } from "../lib";
import type { IconProps } from "./types";

/** Terminal prompt drawn locally to match the shared 24px icon grid. */
export function TerminalIcon(props: IconProps) {
  return (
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
      strokeWidth={2}
      strokeLinecap="round"
      strokeLinejoin="round"
    >
      <title>{props["aria-label"] ?? "terminal"}</title>
      <rect x="3" y="4" width="18" height="16" rx="1" />
      <path d="m7 9 3 3-3 3m6 0h4" />
    </svg>
  );
}
