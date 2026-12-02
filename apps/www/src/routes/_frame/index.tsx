import { createFileRoute } from "@tanstack/react-router";
import type { CSSProperties } from "react";
import { FooterLinks } from "../../components/footer-links";
import { PageContent } from "../../components/page-content";

export const Route = createFileRoute("/_frame/")({ component: Home });

function Home() {
  return (
    <PageContent>
      <article className="flex flex-grow flex-col items-center justify-center">
        <h1
          style={{ "--delay": "150ms" } as CSSProperties}
          className="type mt-4 mb-5 text-center font-sans text-3xl font-bold tracking-tight sm:text-5xl"
        >
          The Email Client For What's Next.
        </h1>
        <h2
          style={{ "--delay": "1300ms" } as CSSProperties}
          className="rise font-mono text-xl font-semibold text-muted-foreground"
        >
          &gt; COMING SOON
          <span aria-hidden="true" className="cursor text-success-foreground">
            █
          </span>
        </h2>
      </article>
      <FooterLinks />
    </PageContent>
  );
}
