import type { QueryClient } from "@tanstack/react-query";
import { createRouter, type RouterHistory } from "@tanstack/react-router";
import { ErrorBoundary } from "../../components/error";
import { LoadingBoundary } from "../../components/loading";
import { NotFoundBoundary } from "../../components/not-found";
import { routeTree } from "../../routeTree.gen";

/** Loaders preload Rust snapshots into the same cache components subscribe to. */
export type AppRouterContext = { queryClient: QueryClient };

/** One fallback policy for production and memory-history route tests. */
export function createAppRouter(history: RouterHistory, queryClient: QueryClient, origin?: string) {
  return createRouter({
    routeTree,
    history,
    origin,
    context: { queryClient },
    isServer: false,
    defaultErrorComponent: ErrorBoundary,
    defaultPendingComponent: LoadingBoundary,
    defaultNotFoundComponent: NotFoundBoundary,
    defaultPendingMs: 200,
    defaultPendingMinMs: 200,
    // Always run loaders on preload; the query cache decides whether data is fresh.
    defaultPreloadStaleTime: 0,
  });
}
