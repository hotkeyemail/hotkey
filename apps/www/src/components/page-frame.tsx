import type { ReactNode } from "react";
import { AsciiBackground } from "./ascii-background";

export function PageFrame({ children }: { children: ReactNode }) {
  return (
    <main className="relative flex min-h-dvh flex-col justify-between overflow-hidden bg-background text-foreground">
      <div className="absolute inset-0 z-10 m-2 overflow-hidden border border-border sm:m-4 md:m-8">
        <AsciiBackground />
        <div className="relative z-20 mx-auto flex h-full flex-col items-center px-6 py-16 sm:px-11 md:px-16 md:py-20">
          {children}
        </div>
      </div>
    </main>
  );
}
