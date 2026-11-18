import { cn } from "../lib";
import type { IconProps } from "./types";

export const TestTubeIcon = (props: IconProps) => (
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
    <title>{props["aria-label"] ?? "test tube"}</title>
    <path
      fillRule="evenodd"
      d="M7 2h10v2h-1v14a4 4 0 0 1-8 0V4H7V2Zm3 2v6h4V4h-4Z"
      clipRule="evenodd"
    />
  </svg>
);
