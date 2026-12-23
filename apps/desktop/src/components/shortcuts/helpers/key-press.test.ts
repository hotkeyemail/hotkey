import { afterEach, beforeEach, expect, test } from "bun:test";
import { focusedArea, readKeyPress } from "./key-press";

class Target extends EventTarget {
  constructor(private readonly ancestors: string[]) {
    super();
  }

  closest(selectors: string) {
    return selectors.split(",").some((selector) => this.ancestors.includes(selector)) ? this : null;
  }
}

const originals = { document: globalThis.document, HTMLElement: globalThis.HTMLElement };
let recording = false;

beforeEach(() => {
  recording = false;
  Object.assign(globalThis, {
    HTMLElement: Target,
    document: {
      querySelector: (selector: string) =>
        recording && selector === '[data-shortcut-recording="true"]' ? new Target([]) : null,
    },
  });
});

afterEach(() => {
  Object.assign(globalThis, originals);
});

function keyPress(key: string, ancestors: string[], options: Partial<KeyboardEvent> = {}) {
  const target = new Target(ancestors);
  return readKeyPress({ key, target, ...options } as KeyboardEvent);
}

test("composition owns a key even when the browser signals it only with key code 229", () => {
  expect(keyPress("c", [], { isComposing: true }).claimedBy).toBe("composition");
  expect(keyPress("c", [], { keyCode: 229 }).claimedBy).toBe("composition");
  expect(keyPress("c", []).claimedBy).toBeNull();
});

test("typing in a reader field keeps its location and leaves modified shortcuts recognizable", () => {
  for (const field of ["input", "textarea", '[role="textbox"]']) {
    expect(keyPress("c", [field, ".reader"])).toMatchObject({
      area: "reader",
      editing: true,
      stroke: "c",
      claimedBy: null,
    });
  }
  expect(keyPress("Enter", ["textarea"], { shiftKey: true })).toMatchObject({
    editing: true,
    stroke: "Shift+Enter",
    claimedBy: null,
  });
  expect(keyPress("c", [".reader"]).editing).toBe(false);
});

test("plain Enter belongs to native controls but remains a shortcut in the reader", () => {
  for (const control of ["button", "a", "input", "select", "textarea", '[role="button"]']) {
    expect(keyPress("Enter", [control, ".reader"]).claimedBy, control).toBe("control");
  }
  expect(keyPress("Enter", [".reader"])).toMatchObject({ stroke: "Enter", claimedBy: null });
});

test("a dialog inside the list protects its keys and leaves the previous focus area alone", () => {
  const ancestors = ["dialog[open]", "dialog", ".inbox-list"];
  expect(keyPress("c", ancestors).inDialog).toBe(true);
  expect(focusedArea({ target: new Target(ancestors) } as FocusEvent)).toBeNull();
  expect(focusedArea({ target: new Target([".inbox-list"]) } as FocusEvent)).toBe("list");
});

test("select menus and shortcut recording claim keys even outside text fields", () => {
  for (const slot of ["select-trigger", "select-content"]) {
    expect(keyPress("c", [`[data-slot=${slot}]`]).claimedBy).toBe("menu");
  }
  recording = true;
  expect(keyPress("c", [".reader"]).claimedBy).toBe("recording");
});
