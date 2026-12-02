import { buttonVariants } from "@hotkey/ui";
import type { ReactNode } from "react";

export const terminalLinkClassName = `${buttonVariants({ variant: "ghost-translucent" })} group w-fit gap-1 font-mono text-sm! hover:bg-transparent! hover:text-success-foreground!`;

export function TerminalLabel({ children }: { children: ReactNode }) {
  return (
    <>
      <span
        aria-hidden="true"
        className="invisible group-hover:visible group-focus-visible:visible"
      >
        &gt;
      </span>
      <span aria-hidden="true">[</span>
      {children}
      <span aria-hidden="true">]</span>
    </>
  );
}
