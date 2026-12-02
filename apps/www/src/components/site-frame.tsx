import { useRouterState } from "@tanstack/react-router";
import type { ReactNode } from "react";
import { AsciiBackground } from "./ascii-background";

const labelClassName =
  "absolute bg-background px-1 font-mono text-xs text-muted-foreground select-none";

function FrameLabels() {
  const pathname = useRouterState({ select: (state) => state.location.pathname });
  return (
    <>
      <span aria-hidden="true" className={`${labelClassName} -top-2.5 left-4`}>
        ┤ HOTKEY ├
      </span>
      <span aria-hidden="true" className={`${labelClassName} -bottom-2.5 right-4`}>
        ┤ {pathname} ├
      </span>
    </>
  );
}

export function SiteFrame({ framed, children }: { framed: boolean; children: ReactNode }) {
  return (
    <main className="relative h-dvh overflow-hidden bg-background text-foreground">
      <div className={`absolute inset-0 z-10 ${framed ? "m-2 sm:m-4 md:m-8" : ""}`}>
        <div className={`absolute inset-0 overflow-hidden ${framed ? "border border-border" : ""}`}>
          <AsciiBackground />
          <div className="relative z-20 h-full overflow-y-auto">{children}</div>
          <div aria-hidden="true" className="scanlines pointer-events-none absolute inset-0 z-30" />
        </div>
        {framed && <FrameLabels />}
      </div>
    </main>
  );
}
