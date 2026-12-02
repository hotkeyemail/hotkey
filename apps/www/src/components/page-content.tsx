import type { ReactNode } from "react";

export function PageContent({ children }: { children: ReactNode }) {
  return (
    <div className="mx-auto flex min-h-full flex-col items-center px-6 pt-16 pb-6 sm:px-11 md:px-16 md:pt-20 md:pb-8">
      {children}
    </div>
  );
}
