import { validateMonitors } from "./monitors";

export const monitors = validateMonitors([
  {
    kind: "http",
    id: "website",
    name: "Website",
    group: "Hotkey",
    url: "https://hotkey.email",
    degradedAboveMs: 3_000,
  },
  {
    kind: "http",
    id: "updates",
    name: "Updates",
    group: "Hotkey",
    url: "https://updates.hotkey.email/healthz",
    degradedAboveMs: 3_000,
  },
  {
    kind: "http",
    id: "glyphs",
    name: "Sender icons",
    group: "Hotkey",
    url: "https://glyphs.hotkey.email/healthz",
    degradedAboveMs: 3_000,
    deployed: false,
  },
]);
