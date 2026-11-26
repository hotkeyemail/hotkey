import { expect, test } from "bun:test";
import { createMemoryHistory, RouterContextProvider } from "@tanstack/react-router";
import { renderToStaticMarkup } from "react-dom/server";
import { ErrorBoundary } from "../components/error";
import { LoadingBoundary } from "../components/loading";
import { NotFoundBoundary } from "../components/not-found";
import { createQueryClient } from "../lib/query";
import { createAppRouter } from "./router";

function renderBoundary(content: React.ReactNode): string {
  const router = createAppRouter(
    createMemoryHistory({ initialEntries: ["/"] }),
    createQueryClient(),
    "http://localhost",
  );
  return renderToStaticMarkup(
    <RouterContextProvider router={router}>{content}</RouterContextProvider>,
  );
}

test("render errors show a safe explanation with retry and inbox recovery", () => {
  const html = renderBoundary(
    <ErrorBoundary error={new Error("private-token=secret")} reset={() => {}} />,
  );
  expect(html).not.toContain("private-token");
  expect(html).toContain('role="alert"');
  expect(html).toContain("Try again");
  expect(html).toContain("Back to inbox");
});

test("loading announces progress without presenting a failure or fake controls", () => {
  const html = renderToStaticMarkup(<LoadingBoundary />);
  expect(html).toContain('role="status"');
  expect(html).toContain("Opening your view.");
  expect(html).not.toContain("<button");
});

test("missing views link to a valid inbox destination without repeating the bad address", () => {
  const html = renderBoundary(<NotFoundBoundary />);
  expect(html).toContain("404");
  expect(html).toContain('href="/"');
  expect(html).toContain("Back to inbox");
});
