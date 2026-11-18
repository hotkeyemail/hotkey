import { afterEach, expect, test } from "bun:test";
import { motionAllowed } from "./index";

type Globals = { window?: unknown; document?: unknown };
const globals = globalThis as Globals;

function stubEnvironment(options: { systemReducesMotion: boolean; motionAttribute?: string }) {
  globals.window = { matchMedia: () => ({ matches: options.systemReducesMotion }) };
  globals.document = { documentElement: { dataset: { motion: options.motionAttribute } } };
}

afterEach(() => {
  globals.window = undefined;
  globals.document = undefined;
});

test("motion plays unless the system or the app turns it off", () => {
  stubEnvironment({ systemReducesMotion: false });
  expect(motionAllowed()).toBe(true);
  stubEnvironment({ systemReducesMotion: false, motionAttribute: "on" });
  expect(motionAllowed()).toBe(true);
});

test("the system reduced-motion setting stops motion", () => {
  stubEnvironment({ systemReducesMotion: true });
  expect(motionAllowed()).toBe(false);
});

test("the in-app animation toggle stops motion", () => {
  stubEnvironment({ systemReducesMotion: false, motionAttribute: "off" });
  expect(motionAllowed()).toBe(false);
});
