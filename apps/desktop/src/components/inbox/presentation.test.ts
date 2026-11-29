import { expect, test } from "bun:test";
import {
  arrivalAfter,
  bodyPreview,
  initials,
  recipientLabel,
  senderAddress,
  senderName,
} from "./presentation";

const named = { name: "Ana Silva", address: "ana@example.test" };
const addressOnly = { name: null, address: "ben@example.test" };
const nameOnly = { name: "Carla", address: "" };
const nothing = { name: null, address: "" };

test("a sender is shown by name, else address, else a plain placeholder", () => {
  expect(senderName(named)).toBe("Ana Silva");
  expect(senderName(addressOnly)).toBe("ben@example.test");
  expect(senderName(nothing)).toBe("Unknown sender");
});

test("the address line appears only when it adds something to the name", () => {
  expect(senderAddress(named)).toBe("ana@example.test");
  expect(senderAddress(addressOnly)).toBeNull();
  expect(senderAddress(nameOnly)).toBeNull();
});

test("a sender whose name contains the separator the old format used stays whole", () => {
  const sender = { name: "Ops · Alerts", address: "ops@example.test" };
  expect(senderName(sender)).toBe("Ops · Alerts");
});

test("recipients are listed as name and address, or just the address", () => {
  expect(recipientLabel(named)).toBe("Ana Silva <ana@example.test>");
  expect(recipientLabel(addressOnly)).toBe("ben@example.test");
});

test("initials come from whole characters of the name, else the address", () => {
  expect(initials(named)).toBe("AS");
  expect(initials(addressOnly)).toBe("B");
  expect(initials({ name: "\u{1F600} Smile Co", address: "" })).toBe("\u{1F600}S");
  expect(initials(nothing)).toBe("?");
});

test("a collapsed message previews its text on one line and shortens a long one", () => {
  expect(bodyPreview("Hello,\n\n  see you   soon.")).toBe("Hello, see you soon.");
  expect(bodyPreview("")).toBe("");
  const long = bodyPreview("word ".repeat(60));
  expect(long.endsWith("…")).toBe(true);
  expect(Array.from(long).length).toBeLessThanOrEqual(111);
});

test("stepping reads the way the key moves and a jump reads the way the list continues", () => {
  expect(arrivalAfter("next")).toEqual({ kind: "stepped", direction: "forward" });
  expect(arrivalAfter("previous")).toEqual({ kind: "stepped", direction: "backward" });
  expect(arrivalAfter("first")).toEqual({ kind: "jumped", direction: "forward" });
  expect(arrivalAfter("last")).toEqual({ kind: "jumped", direction: "backward" });
});
