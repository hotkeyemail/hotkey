import { TooltipProvider } from "@hotkey/ui";
import type { ReactNode } from "react";
import type { Theme } from "../../theme/theme";
import { Brand } from "./brand";
import { Footer } from "./footer";
import { CONTAINER } from "./helpers/layout";

export function PageShell({
  theme,
  updatedAt,
  children,
}: {
  theme: Theme | null;
  updatedAt: string;
  children: ReactNode;
}) {
  return (
    <TooltipProvider>
      <div className="flex min-h-dvh flex-col">
        <header className="border-b border-border">
          <div className={`${CONTAINER} flex h-14 items-stretch`}>
            <Brand />
          </div>
        </header>
        <main className={`${CONTAINER} flex-1 space-y-10 py-10`}>{children}</main>
        <Footer theme={theme} updatedAt={updatedAt} />
      </div>
    </TooltipProvider>
  );
}
