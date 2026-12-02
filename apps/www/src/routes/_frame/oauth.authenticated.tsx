import { CheckIcon } from "@hotkey/ui/icons";
import { createFileRoute } from "@tanstack/react-router";
import type { CSSProperties } from "react";
import { PageContent } from "../../components/page-content";

export const Route = createFileRoute("/_frame/oauth/authenticated")({
  head: () => ({ meta: [{ title: "Authentication completed · Hotkey" }] }),
  component: Authenticated,
});

function Authenticated() {
  return (
    <PageContent>
      <article className="flex flex-grow flex-col items-center justify-center gap-5 text-center">
        <span className="pop grid size-14 place-items-center border border-border bg-background">
          <CheckIcon className="size-7 text-success-foreground" />
        </span>
        <h1
          style={{ "--delay": "200ms" } as CSSProperties}
          className="type font-sans text-3xl font-bold tracking-tight sm:text-5xl"
        >
          AUTHENTICATION COMPLETED
        </h1>
        <p
          style={{ "--delay": "1300ms" } as CSSProperties}
          className="rise font-mono text-lg text-muted-foreground"
        >
          &gt; YOU CAN CLOSE THIS WINDOW
          <span aria-hidden="true" className="cursor text-success-foreground">
            █
          </span>
        </p>
      </article>
    </PageContent>
  );
}
