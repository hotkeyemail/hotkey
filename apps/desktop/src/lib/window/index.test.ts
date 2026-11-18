import { beforeEach, expect, mock, test } from "bun:test";

let invocations: { command: string; args: unknown }[] = [];
let transportFails = false;
mock.module("@tauri-apps/api/core", () => ({
  invoke: async (command: string, args?: unknown) => {
    invocations.push({ command, args });
    if (transportFails) {
      throw new Error("no desktop shell");
    }
    return null;
  },
}));
const { announceWindowReady, enterAppWindow } = await import("./index");

beforeEach(() => {
  invocations = [];
  transportFails = false;
});

test("entering the app tolerates a failing transport, retries, then requests only once", async () => {
  transportFails = true;
  await expect(enterAppWindow()).resolves.toBeUndefined();

  transportFails = false;
  invocations = [];
  await Promise.all([enterAppWindow(), enterAppWindow()]);
  await enterAppWindow();
  expect(invocations).toEqual([{ command: "set_window_chrome", args: { chrome: "app" } }]);
});

test("announcing readiness asks Rust to show the window after painting", async () => {
  await announceWindowReady();
  expect(invocations).toEqual([{ command: "window_ready", args: undefined }]);
});

test("announcing readiness never throws when the transport fails", async () => {
  transportFails = true;
  await expect(announceWindowReady()).resolves.toBeUndefined();
});
