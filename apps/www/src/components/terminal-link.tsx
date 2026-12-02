import { buttonVariants } from "@hotkey/ui";
import type { ReactNode } from "react";

export const terminalLinkClassName = `${buttonVariants({ variant: "ghost-translucent" })} group w-fit gap-1.5 font-mono text-sm! hover:bg-transparent!`;

const bracketClassName =
  "invisible text-xl leading-none group-hover:visible group-focus-visible:visible";

export function TerminalLabel({ children }: { children: ReactNode }) {
  return (
    <>
      <span aria-hidden="true" className={bracketClassName}>
        [
      </span>
      {children}
      <span aria-hidden="true" className={bracketClassName}>
        ]
      </span>
    </>
  );
}
