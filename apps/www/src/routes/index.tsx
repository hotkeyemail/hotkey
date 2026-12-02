import { createFileRoute } from "@tanstack/react-router";
import type { CSSProperties } from "react";
import { FooterLinks } from "../components/footer-links";
import { PageFrame } from "../components/page-frame";

export const Route = createFileRoute("/")({ component: Home });

function Home() {
  return (
    <PageFrame>
      <article className="flex flex-grow flex-col items-center justify-center">
        <h1
          style={{ "--delay": "150ms" } as CSSProperties}
          className="rise mt-4 mb-5 text-center font-sans text-3xl font-bold tracking-tight sm:text-5xl"
        >
          The Email Client For Developers.
        </h1>
        <h2
          style={{ "--delay": "300ms" } as CSSProperties}
          className="rise font-mono text-xl font-semibold text-muted-foreground"
        >
          COMING SOON...
        </h2>
      </article>
      <FooterLinks />
    </PageFrame>
  );
}
