import { createRootRoute, HeadContent, Outlet, Scripts } from "@tanstack/react-router";

import { getTheme } from "../theme/theme";
import "../styles.css";

export const Route = createRootRoute({
  head: () => ({
    meta: [
      { charSet: "utf-8" },
      { name: "viewport", content: "width=device-width, initial-scale=1" },
      { title: "Hotkey Status" },
    ],
  }),
  beforeLoad: async () => ({ theme: await getTheme() }),
  component: Root,
});

function Root() {
  const { theme } = Route.useRouteContext();
  return (
    <html lang="en" className={theme ?? undefined}>
      <head>
        <HeadContent />
      </head>
      <body>
        <Outlet />
        <Scripts />
      </body>
    </html>
  );
}
