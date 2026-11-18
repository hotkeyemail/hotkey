import { QueryClient } from "@tanstack/react-query";

/**
 * One cache policy for Rust-backed snapshots, shared by production and tests.
 *
 * Every query and mutation is a local Tauri command, so browser connectivity
 * says nothing about whether it can run (`networkMode: "always"`). Rust owns
 * persistence, provider retries and freshness; this cache only holds
 * replaceable snapshots. Nothing refetches implicitly on focus, reconnect or
 * remount, and failures surface immediately instead of being retried.
 *
 * Each resource sets its own `staleTime`/`gcTime` beside its query options.
 */
export function createQueryClient(): QueryClient {
  return new QueryClient({
    defaultOptions: {
      queries: {
        networkMode: "always",
        retry: false,
        // A failed snapshot stays failed until a route retry or reload asks again.
        retryOnMount: false,
        refetchOnWindowFocus: false,
        refetchOnReconnect: false,
      },
      mutations: {
        networkMode: "always",
        // Repeating a command can apply it twice (a second star toggle reverses the
        // first), and a transport failure may arrive after Rust already committed.
        retry: false,
      },
    },
  });
}
