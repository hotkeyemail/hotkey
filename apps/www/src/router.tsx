import { Button, buttonVariants } from "@hotkey/ui";
import { createRouter, Link, useRouter } from "@tanstack/react-router";
import { PageFrame } from "./components/page-frame";
import { routeTree } from "./routeTree.gen";

function NotFound() {
  return (
    <PageFrame>
      <Message title="PAGE NOT FOUND" detail="THE PAGE YOU ARE LOOKING FOR DOES NOT EXIST">
        <Link to="/" className={buttonVariants({ variant: "outline" })}>
          Back to home
        </Link>
      </Message>
    </PageFrame>
  );
}

function RouteError({ reset }: { reset: () => void }) {
  const router = useRouter();
  return (
    <PageFrame>
      <Message title="SOMETHING WENT WRONG" detail="THIS PAGE COULD NOT BE SHOWN">
        <Button
          variant="outline"
          onClick={() => {
            reset();
            router.invalidate();
          }}
        >
          Try again
        </Button>
      </Message>
    </PageFrame>
  );
}

function Message({
  title,
  detail,
  children,
}: {
  title: string;
  detail: string;
  children: React.ReactNode;
}) {
  return (
    <article className="rise flex flex-grow flex-col items-center justify-center gap-5 text-center">
      <h1 className="font-sans text-3xl font-bold tracking-tight sm:text-5xl">{title}</h1>
      <p className="font-mono text-lg text-muted-foreground">{detail}</p>
      {children}
    </article>
  );
}

export function getRouter() {
  return createRouter({
    routeTree,
    defaultNotFoundComponent: NotFound,
    defaultErrorComponent: RouteError,
  });
}

declare module "@tanstack/react-router" {
  interface Register {
    router: ReturnType<typeof getRouter>;
  }
}
