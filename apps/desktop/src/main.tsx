import { ToastProvider } from "@hotkey/ui";
import { QueryClientProvider } from "@tanstack/react-query";
import { createHashHistory, RouterProvider } from "@tanstack/react-router";
import { createRoot } from "react-dom/client";
import { applyPreferencesToDocument, preferencesQuery } from "./lib/preferences";
import { createQueryClient } from "./lib/query";
import { toastManager } from "./lib/toasts";
import { syncWindowTheme } from "./lib/window";
import { createAppRouter } from "./routes/router";
import "@hotkey/ui/fonts.css";
import "./style.css";

document.addEventListener("contextmenu", (event) => event.preventDefault());

const queryClient = createQueryClient();
let appliedPreferences: ReturnType<typeof readPreferences>;
function readPreferences() {
  return queryClient.getQueryData(preferencesQuery.queryKey)?.values;
}

queryClient.getQueryCache().subscribe((event) => {
  if (event.type !== "updated") {
    return;
  }
  const preferences = readPreferences();
  if (!preferences || preferences === appliedPreferences) {
    return;
  }
  applyPreferencesToDocument(preferences, document.documentElement);
  if (preferences.theme !== appliedPreferences?.theme) {
    void syncWindowTheme(preferences.theme);
  }
  appliedPreferences = preferences;
});

const router = createAppRouter(createHashHistory(), queryClient);
declare module "@tanstack/react-router" {
  interface Register {
    router: typeof router;
  }
}
const root = document.getElementById("root");
if (!root) {
  throw new Error("Application root is missing");
}
createRoot(root).render(
  <QueryClientProvider client={queryClient}>
    <ToastProvider toastManager={toastManager} limit={6}>
      <RouterProvider router={router} />
    </ToastProvider>
  </QueryClientProvider>,
);
