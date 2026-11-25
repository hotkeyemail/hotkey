import { ToastProvider } from "@hotkey/ui";
import { QueryClientProvider } from "@tanstack/react-query";
import { createHashHistory, RouterProvider } from "@tanstack/react-router";
import { createRoot } from "react-dom/client";
import { createQueryClient } from "./lib/query";
import { toastManager } from "./lib/toasts";
import { createAppRouter } from "./routes/router";
import "@hotkey/ui/fonts.css";
import "./style.css";

const queryClient = createQueryClient();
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
