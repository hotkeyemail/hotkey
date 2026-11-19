import { cn } from "../lib";
import type { IconProps } from "./types";

/** An octagonal stop sign with an exclamation mark, for Spam. */
export const SpamIcon = (props: IconProps) => (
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
    <title>{props["aria-label"] ?? "spam"}</title>
    <path fillRule="evenodd" d="M8 2h8l6 6v8l-6 6H8l-6-6V8l6-6Zm3 4v8h2V6h-2Zm0 10v2h2v-2h-2Z" />
  </svg>
);
