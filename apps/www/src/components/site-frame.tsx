import type { ReactNode } from "react";
import { AsciiBackground } from "./ascii-background";

const frameClassName = "z-10 m-2 border border-border sm:m-4 md:m-8";

export function SiteFrame({ framed, children }: { framed: boolean; children: ReactNode }) {
  return (
    <main className="relative h-dvh overflow-hidden bg-background text-foreground">
      <div className={`absolute inset-0 overflow-hidden ${framed ? frameClassName : ""}`}>
        <AsciiBackground />
        <div
          id="site-scroll"
          data-scroll-restoration-id="site-scroll"
          className="relative z-20 h-full overflow-y-auto"
        >
          {children}
        </div>
      </div>
    </main>
  );
}
