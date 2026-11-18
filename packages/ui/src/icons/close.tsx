import { cn } from "../lib";
import type { IconProps } from "./types";

export const CloseIcon = (props: IconProps) => {
  return (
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
      <title>{props["aria-label"] ?? "close"}</title>
      <path d="M11.9997 10.5865L16.9495 5.63672L18.3637 7.05093L13.4139 12.0007L18.3637 16.9504L16.9495 18.3646L11.9997 13.4149L7.04996 18.3646L5.63574 16.9504L10.5855 12.0007L5.63574 7.05093L7.04996 5.63672L11.9997 10.5865Z" />
    </svg>
  );
};
