import { createRouter, Link, useRouter } from "@tanstack/react-router";
import { routeTree } from "./routeTree.gen";

function NotFound() {
  return (
    <main className="mx-auto max-w-3xl space-y-3 px-4 py-10">
      <h1 className="text-lg font-semibold">Not found</h1>
      <Link to="/" className="text-sm underline-offset-4 hover:underline">
        Back to all services
      </Link>
    </main>
  );
}

function RouteError({ reset }: { reset: () => void }) {
  const router = useRouter();
  const retry = () => {
    reset();
    router.invalidate();
  };
  return (
    <main className="mx-auto max-w-3xl space-y-3 px-4 py-10">
      <h1 className="text-lg font-semibold">Status is unavailable</h1>
      <button type="button" onClick={retry} className="text-sm underline-offset-4 hover:underline">
        Try again
      </button>
    </main>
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
