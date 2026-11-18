import { cn } from "../lib";
import type { IconProps } from "./types";

export const AddIcon = (props: IconProps) => {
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
      <title>{props["aria-label"] ?? "add"}</title>
      <path d="M11 11V5H13V11H19V13H13V19H11V13H5V11H11Z" />
    </svg>
  );
};
