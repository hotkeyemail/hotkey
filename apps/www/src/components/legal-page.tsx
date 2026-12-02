import { buttonVariants } from "@hotkey/ui";
import { Link } from "@tanstack/react-router";
import type { ReactNode } from "react";

export interface LegalSection {
  heading: string;
  paragraphs: readonly string[];
}

export function LegalPage({
  title,
  updated,
  sections,
  children,
}: {
  title: string;
  updated: string;
  sections: readonly LegalSection[];
  children?: ReactNode;
}) {
  return (
    <main className="min-h-dvh bg-background p-2 text-foreground sm:p-4 md:p-8">
      <div className="rise mx-auto min-h-[calc(100dvh-1rem)] max-w-3xl border border-border px-6 py-10 sm:px-11 md:py-16">
        <Link to="/" className={`${buttonVariants({ variant: "ghost-translucent" })} font-mono`}>
          ← HOTKEY
        </Link>
        <h1 className="mt-8 font-sans text-3xl font-bold tracking-tight sm:text-4xl">{title}</h1>
        <p className="mt-2 font-mono text-sm text-muted-foreground">LAST UPDATED {updated}</p>
        {children}
        <div className="mt-10 space-y-8">
          {sections.map((section) => (
            <section key={section.heading} className="space-y-3">
              <h2 className="font-sans text-lg font-semibold">{section.heading}</h2>
              {section.paragraphs.map((paragraph) => (
                <p key={paragraph} className="text-sm leading-relaxed text-muted-foreground">
                  {paragraph}
                </p>
              ))}
            </section>
          ))}
        </div>
        <nav className="mt-12 flex flex-wrap gap-x-4 gap-y-2 border-t border-border pt-6 font-mono text-sm">
          <Link
            to="/legal/privacy-policy"
            className={buttonVariants({ variant: "ghost-translucent" })}
          >
            PRIVACY POLICY
          </Link>
          <Link
            to="/legal/terms-of-service"
            className={buttonVariants({ variant: "ghost-translucent" })}
          >
            TERMS OF SERVICE
          </Link>
        </nav>
      </div>
    </main>
  );
}
