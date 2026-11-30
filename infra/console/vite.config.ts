import { readFileSync } from "node:fs";
import tailwindcss from "@tailwindcss/vite";
import { tanstackStart } from "@tanstack/react-start/plugin/vite";
import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

export default defineConfig({
  plugins: [
    tanstackStart(),
    tailwindcss(),
    react(),
    {
      name: "hotkey-ui-license",
      apply: "build",
      generateBundle() {
        if (this.environment.name === "client") {
          this.emitFile({
            type: "asset",
            fileName: "licenses/hotkey-ui-LICENSE.txt",
            source: readFileSync(new URL("../../packages/ui/LICENSE", import.meta.url), "utf8"),
          });
        }
      },
    },
  ],
});
