import { expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import capability from "../../../src-tauri/capabilities/main.json";

const source = (path: string) => readFileSync(new URL(path, import.meta.url), "utf8");

// Tauri denies a command the app manifest or the window's capability leaves out, so a
// command that is generated but not granted fails only at runtime.
test("every generated command is in the app manifest and granted to the main window", () => {
  const generated = [
    ...source("./generated/bindings.ts").matchAll(/__TAURI_INVOKE\("([a-z_]+)"/g),
  ].map(([, name]) => name);
  const manifest = [...source("../../../src-tauri/build.rs").matchAll(/^\s+"([a-z_]+)",$/gm)].map(
    ([, name]) => name,
  );
  expect(generated.length).toBeGreaterThan(0);
  for (const name of generated) {
    expect(manifest).toContain(name);
    expect(capability.permissions).toContain(`allow-${name?.replaceAll("_", "-")}`);
  }
});
