import { readFileSync } from "node:fs";
import tailwindcss from "@tailwindcss/vite";
import { tanstackRouter } from "@tanstack/router-plugin/vite";
import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

export default defineConfig({
  plugins: [
    tanstackRouter({ target: "react", autoCodeSplitting: true }),
    tailwindcss(),
    react(),
    {
      name: "hotkey-ui-license",
      generateBundle() {
        this.emitFile({
          type: "asset",
          fileName: "licenses/hotkey-ui-LICENSE.txt",
          source: readFileSync(new URL("../../packages/ui/LICENSE", import.meta.url), "utf8"),
        });
      },
    },
  ],
  clearScreen: false,
  server: {
    host: "localhost",
    port: 1420,
    strictPort: true,
    watch: { ignored: ["**/src-tauri/**"] },
  },
  envPrefix: ["VITE_"],
  build: { target: "safari16" },
});
