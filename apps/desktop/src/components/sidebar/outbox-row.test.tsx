import { expect, test } from "bun:test";
import { QueryClientProvider } from "@tanstack/react-query";
import { createMemoryHistory, RouterContextProvider } from "@tanstack/react-router";
import { renderToStaticMarkup } from "react-dom/server";
import { outgoingQuery } from "../../lib/outgoing";
import { createQueryClient } from "../../lib/query";
import { createAppRouter } from "../../routes/router";
import { SidebarOutboxRow } from "./outbox-row";

test("an unreadable Outbox stays accessible until a retry confirms the queue is empty", async () => {
  const queryClient = createQueryClient();
  const router = createAppRouter(
    createMemoryHistory({ initialEntries: ["/"] }),
    queryClient,
    "http://localhost",
  );
  const options = outgoingQuery(1);
  const render = () =>
    renderToStaticMarkup(
      <QueryClientProvider client={queryClient}>
        <RouterContextProvider router={router}>
          <SidebarOutboxRow accountIds={[1]} accountId={1} active={false} />
        </RouterContextProvider>
      </QueryClientProvider>,
    );

  try {
    await expect(
      queryClient.fetchQuery({
        ...options,
        queryFn: async () => {
          throw new Error("Outgoing snapshot unavailable");
        },
      }),
    ).rejects.toThrow("Outgoing snapshot unavailable");

    const unreadable = render();
    expect(unreadable).toContain('data-shown="true"');
    expect(unreadable).toContain('href="/outbox?account=1"');
    expect(unreadable).not.toContain("inert=");

    await queryClient.fetchQuery({ ...options, queryFn: async () => [] });
    const empty = render();
    expect(empty).toContain('data-shown="false"');
    expect(empty).toContain("inert=");
  } finally {
    queryClient.clear();
  }
});
