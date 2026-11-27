import { expect, test } from "bun:test";
import { slashMenuDirection } from "./slash-menu";

const unmodified = { ctrlKey: false, altKey: false, metaKey: false, shiftKey: false };

test("block menu arrows and Control motions agree", () => {
  expect(slashMenuDirection({ ...unmodified, key: "ArrowDown" })).toBe(1);
  expect(slashMenuDirection({ ...unmodified, key: "ArrowUp" })).toBe(-1);
  expect(slashMenuDirection({ ...unmodified, ctrlKey: true, key: "j" })).toBe(1);
  expect(slashMenuDirection({ ...unmodified, ctrlKey: true, key: "k" })).toBe(-1);
});

test("letters and unrelated chords remain available to the editor", () => {
  expect(slashMenuDirection({ ...unmodified, key: "j" })).toBe(0);
  expect(slashMenuDirection({ ...unmodified, key: "k" })).toBe(0);
  expect(slashMenuDirection({ ...unmodified, metaKey: true, key: "k" })).toBe(0);
  expect(slashMenuDirection({ ...unmodified, shiftKey: true, key: "ArrowDown" })).toBe(0);
});
