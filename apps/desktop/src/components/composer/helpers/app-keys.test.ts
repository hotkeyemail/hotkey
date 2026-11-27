import { describe, expect, test } from "bun:test";
import { defaults } from "../../../lib/shortcuts";
import { belongsToApp } from "./app-keys";

describe("keys the editor passes to the app", () => {
  test("includes send and the formatting commands ProseMirror would otherwise claim", () => {
    for (const stroke of ["Mod+Enter", "Mod+b", "Mod+i", "Mod+Shift+k", "Mod+e"]) {
      expect(belongsToApp(defaults, stroke)).toBe(true);
    }
  });

  test("keeps editing keys in the editor", () => {
    for (const stroke of ["Enter", "Escape", "Tab", "Shift+Enter", "Mod+z", "b"]) {
      expect(belongsToApp(defaults, stroke)).toBe(false);
    }
  });

  test("follows rebinding", () => {
    const rebound = {
      ...defaults,
      overrides: { ...defaults.overrides, superhuman: { toggleBold: ["Mod+y"] } },
    };
    expect(belongsToApp(rebound, "Mod+y")).toBe(true);
    expect(belongsToApp(rebound, "Mod+b")).toBe(false);
  });
});
