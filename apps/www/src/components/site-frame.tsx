import type { ReactNode } from "react";
import { AsciiBackground } from "./ascii-background";

export function SiteFrame({ children }: { children: ReactNode }) {
  return (
    <main className="relative h-dvh overflow-hidden bg-background text-foreground">
      <div className="absolute inset-0 z-10 m-2 overflow-hidden border border-border sm:m-4 md:m-8">
        <AsciiBackground />
        <div className="relative z-20 h-full overflow-y-auto">{children}</div>
      </div>
    </main>
  );
}
