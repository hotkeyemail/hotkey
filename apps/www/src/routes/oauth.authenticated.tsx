import { CheckIcon } from "@hotkey/ui/icons";
import { createFileRoute } from "@tanstack/react-router";
import type { CSSProperties } from "react";
import { PageFrame } from "../components/page-frame";

export const Route = createFileRoute("/oauth/authenticated")({
  head: () => ({ meta: [{ title: "Authentication completed · Hotkey" }] }),
  component: Authenticated,
});

function Authenticated() {
  return (
    <PageFrame>
      <article className="flex flex-grow flex-col items-center justify-center gap-5 text-center">
        <span className="pop grid size-14 place-items-center border border-border bg-background text-foreground">
          <CheckIcon className="size-7" />
        </span>
        <h1
          style={{ "--delay": "200ms" } as CSSProperties}
          className="rise font-sans text-3xl font-bold tracking-tight sm:text-5xl"
        >
          AUTHENTICATION COMPLETED
        </h1>
        <p
          style={{ "--delay": "350ms" } as CSSProperties}
          className="rise font-mono text-lg text-muted-foreground"
        >
          YOU CAN CLOSE THIS WINDOW
        </p>
      </article>
    </PageFrame>
  );
}
